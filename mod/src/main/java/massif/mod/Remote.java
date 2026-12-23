package massif.mod;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import io.netty.channel.Channel;
import io.netty.channel.ChannelFuture;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import io.netty.channel.ChannelPipeline;
import io.netty.handler.codec.ByteToMessageDecoder;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.security.SecureRandom;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.stream.Stream;
import massif.mod.mixin.RegionFileStorageAccess;
import massif.mod.mixin.ServerConnectionListenerAccess;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.network.chat.ClickEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.ServerConnectionListener;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.storage.LevelResource;

/**
 * A Massif joined straight to the server, through the game's own port: no game runs beside it. The server answers it
 * as the player's game answers Massif (see {@link Bridge}): the land, written as a world of its own, sent over to it,
 * and each change Massif exports read back, compared with that land and written into the world, as a player's is.
 *
 * <p>Who it is: the first time, the player it names, online, confirms it in their chat ({@code /massif-confirm}); the
 * server then knows that Massif by its public key: each time, it gives a new challenge, which the Massif signs (Ed25519),
 * so that what crosses the network lets no one pass for it. An operator gets in at once, as an editor; a player the admins allowed
 * too, as they allowed. Anyone else waits, until an operator or an editor lets them in, in their chat, in their Massif
 * or with {@code /massif-allow} ({@link ServerCommands}), and is known from then on.
 *
 * <p>On the wire, after {@link #MAGIC} each way, each frame is a {@code u32} length (little endian, the kind byte
 * included), a kind byte and its payload: JSON, a file of the link's folder (its path, a {@code u16} length first, then
 * its bytes) or a file removed. A Massif's folder mirrors the one kept here, {@code massif/remote/<id>} in the world.
 */
final class Remote implements Who {
	/** What a Massif says first: no Minecraft packet starts so, the game's second byte being its packet's id, 0. */
	static final byte[] MAGIC = "MASSIF\1".getBytes(StandardCharsets.US_ASCII);
	static final int JSON = 0, FILE = 1, DELETE = 2;
	/** The most a Massif's frame may weigh: an export of a large change fits. */
	static final int MOST = 256 << 20;
	/** The most a frame may weigh from one not let in yet: a hello. */
	static final int MOST_OUTSIDE = 4096;
	/** How long a Massif has to say hello. */
	static final long HELLO = 15_000;
	/** What an Ed25519 public key's 32 bytes follow in the form Java reads. */
	private static final byte[] ED25519 = HexFormat.of().parseHex("302a300506032b6570032100");
	/** The most people waiting at once. */
	static final int QUEUE = 16;
	/** How long the player a Massif names has to confirm it, before it waits for an editor instead. */
	static final long CONFIRM = 120_000;
	private static final Gson GSON = new Gson();
	/** The disk's work and the frames out, in order, off the server's thread. */
	private static final ExecutorService OUT = Executors.newSingleThreadExecutor(r -> {
		Thread t = new Thread(r, "Massif remote");
		t.setDaemon(true);
		return t;
	});
	private static final List<Remote> all = new ArrayList<>();
	private static int numbers;

	enum Stage { HELLO, WAITING, IN, GONE }

	final Channel channel;
	final MinecraftServer server;
	/** Its number while it waits, for the commands. */
	final int number = ++numbers;
	/** Changed on the server's thread, read by the connection's. */
	volatile Stage stage = Stage.HELLO;
	private final String challenge = random(32);
	String name = "Massif", hash, code;
	UUID id;
	/** Whether {@link #id} is a player's, confirmed in their chat or known from before; else the Massif's own. */
	boolean confirmed;
	private long since, confirmUntil;
	private boolean whole = true;
	private int radius = MassifServer.RADIUS;
	private ResourceKey<Level> dimension = Level.OVERWORLD;
	private ChunkPos at = new ChunkPos(0, 0);
	private Path dir;
	private Link link;
	private boolean asking, busy;
	private long receiving, handled, liveIn = System.currentTimeMillis(), viewAt, liveAt, peersAt;
	private Link.Request request;
	private Diff diff;
	private Link.View told;
	private final Map<String, JsonObject> seen = new HashMap<>();

	private Remote(Channel channel, MinecraftServer server) {
		this.channel = channel;
		this.server = server;
		this.since = System.currentTimeMillis();
	}

	// ----------------------------------------------------------- Who --

	@Override
	public UUID id() {
		return id;
	}

	@Override
	public UUID key() {
		return UUID.nameUUIDFromBytes(("massif-remote:" + id).getBytes(StandardCharsets.UTF_8));
	}

	@Override
	public String name() {
		return name;
	}

	@Override
	public ServerLevel level() {
		ServerLevel level = server.getLevel(dimension);
		return level != null ? level : server.overworld();
	}

	@Override
	public ChunkPos at() {
		return at;
	}

	/** What the server says to it, on the server's thread: as the game takes it for its Massif ({@link Bridge#fromServer}). */
	@Override
	public void send(CompoundTag m) {
		if (stage != Stage.IN) return;
		switch (m.getStringOr("op", "")) {
			case "state" -> {
				boolean admin = m.getBooleanOr("admin", false), allowed = m.getBooleanOr("allowed", false);
				if (!allowed) {
					bye("You may no longer work with Massif on this server");
					return;
				}
				JsonObject o = new JsonObject();
				o.addProperty("role", admin ? "owner" : m.getBooleanOr("viewer", false) ? "viewer" : "editor");
				o.addProperty("multiplayer", true);
				file("standing.json", o.toString().getBytes(StandardCharsets.UTF_8));
				Component said = m.get("said") == null ? null : ComponentSerialization.CODEC.parse(NbtOps.INSTANCE, m.get("said")).result().orElse(null);
				if (said != null) say(said.getString());
			}
			case "chunks" -> land(m);
			case "live" -> {
				if (m.getBooleanOr("own", false)) file("live-in/" + ++liveIn + "-" + m.getLongOr("seq", 0) + ".ack", new byte[0]);
				else file("live-in/" + ++liveIn + ".mdlt", m.getByteArray("data").orElse(new byte[0]));
			}
			case "eye" -> {
				String who = m.getStringOr("player", "");
				Link.View v = unpack(m.getIntArray("view").orElse(new int[0]));
				if (v == null) {
					seen.remove(who);
					return;
				}
				JsonObject o = new JsonObject();
				o.addProperty("name", m.getStringOr("name", ""));
				o.addProperty("color", m.getIntOr("color", 0xFFFFFF));
				o.add("view", GSON.toJsonTree(v));
				o.addProperty("time", System.currentTimeMillis());
				seen.put(who, o);
			}
			default -> {}
		}
	}

	// ------------------------------------------------------ the port --

	/** The server's port takes Massifs too: each connection's first bytes tell. On a dedicated server, once it listens. */
	static void listen(MinecraftServer server) {
		ServerConnectionListener listener = server.getConnection();
		if (listener == null) return;
		for (ChannelFuture f : ((ServerConnectionListenerAccess) listener).massif$channels()) {
			f.channel().pipeline().addFirst("massif_accept", new ChannelInboundHandlerAdapter() {
				@Override
				public void channelRead(ChannelHandlerContext ctx, Object msg) {
					// Before the game's own handlers, which the acceptor next in line adds.
					if (msg instanceof Channel child) child.pipeline().addFirst("massif_sniff", new Sniff(server));
					ctx.fireChannelRead(msg);
				}
			});
			MassifServer.LOG.info("Massif: Massifs may join through the server's port, {}", f.channel().localAddress());
		}
	}

	/** A connection's first bytes: a Massif's, or the game's, which then goes on as if it had never been looked at. */
	private static final class Sniff extends ByteToMessageDecoder {
		private final MinecraftServer server;

		Sniff(MinecraftServer server) {
			this.server = server;
		}

		@Override
		protected void decode(ChannelHandlerContext ctx, ByteBuf in, List<Object> out) {
			int n = Math.min(in.readableBytes(), MAGIC.length);
			for (int i = 0; i < n; i++) {
				if (in.getByte(in.readerIndex() + i) != MAGIC[i]) {
					// The game's: what was read goes on to its handlers.
					ctx.pipeline().remove(this);
					return;
				}
			}
			if (n < MAGIC.length) return;
			in.skipBytes(MAGIC.length);
			ChannelPipeline p = ctx.pipeline();
			for (String handler : new ArrayList<>(p.toMap().keySet())) if (!handler.equals(ctx.name())) p.remove(handler);
			Remote r = new Remote(ctx.channel(), server);
			p.addLast("massif_frames", new Frames(r));
			ctx.writeAndFlush(Unpooled.wrappedBuffer(MAGIC));
			server.execute(() -> {
				all.add(r);
				r.json("prove", "challenge", r.challenge);
			});
			p.remove(this);
		}
	}

	private static final class Frames extends ByteToMessageDecoder {
		private final Remote r;

		Frames(Remote r) {
			this.r = r;
		}

		@Override
		protected void decode(ChannelHandlerContext ctx, ByteBuf in, List<Object> out) {
			if (in.readableBytes() < 4) return;
			long len = in.getUnsignedIntLE(in.readerIndex());
			if (len == 0 || len > (r.stage == Stage.IN ? MOST : MOST_OUTSIDE) + 1L) {
				ctx.close();
				return;
			}
			if (in.readableBytes() < 4 + len) return;
			in.skipBytes(4);
			int kind = in.readUnsignedByte();
			byte[] payload = new byte[(int) len - 1];
			in.readBytes(payload);
			r.server.execute(() -> r.came(kind, payload));
		}

		@Override
		public void channelInactive(ChannelHandlerContext ctx) throws Exception {
			r.server.execute(r::closed);
			super.channelInactive(ctx);
		}

		@Override
		public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
			MassifServer.LOG.debug("Massif: a joined Massif's connection failed", cause);
			ctx.close();
		}
	}

	// ----------------------------------------------------- frames out --

	private void frame(int kind, byte[] payload) {
		ByteBuf b = Unpooled.buffer(5 + payload.length);
		b.writeIntLE(payload.length + 1);
		b.writeByte(kind);
		b.writeBytes(payload);
		channel.writeAndFlush(b);
	}

	private void json(JsonObject o) {
		byte[] bytes = o.toString().getBytes(StandardCharsets.UTF_8);
		OUT.execute(() -> frame(JSON, bytes));
	}

	private void json(String type, String key, String value) {
		JsonObject o = new JsonObject();
		o.addProperty("t", type);
		if (key != null) o.addProperty(key, value);
		json(o);
	}

	private static byte[] filed(String path, byte[] data) {
		byte[] p = path.getBytes(StandardCharsets.UTF_8);
		byte[] out = new byte[2 + p.length + data.length];
		out[0] = (byte) p.length;
		out[1] = (byte) (p.length >> 8);
		System.arraycopy(p, 0, out, 2, p.length);
		System.arraycopy(data, 0, out, 2 + p.length, data.length);
		return out;
	}

	/** A file for the Massif's folder, at {@code path} in it. */
	private void file(String path, byte[] data) {
		OUT.execute(() -> frame(FILE, filed(path, data)));
	}

	private void say(String text) {
		json("say", "text", text);
	}

	private void bye(String reason) {
		if (stage == Stage.GONE) return;
		json("bye", "reason", reason);
		Stage was = stage;
		stage = Stage.GONE;
		OUT.execute(channel::close);
		gone(was);
	}

	// ----------------------------------------------------- frames in --

	/** A frame from the Massif, on the server's thread. */
	private void came(int kind, byte[] payload) {
		if (stage == Stage.GONE || MassifServer.journal == null) return;
		try {
			if (kind == JSON) {
				JsonObject o = JsonParser.parseString(new String(payload, StandardCharsets.UTF_8)).getAsJsonObject();
				String t = o.has("t") ? o.get("t").getAsString() : "";
				if (stage == Stage.HELLO && t.equals("hello")) hello(o);
				else if (stage == Stage.IN && t.equals("answer")) answer(o);
			} else if (kind == FILE && stage == Stage.IN) {
				int n = (payload[0] & 0xFF) | (payload[1] & 0xFF) << 8;
				String path = new String(payload, 2, n, StandardCharsets.UTF_8);
				byte[] data = Arrays.copyOfRange(payload, 2 + n, payload.length);
				took(path, data);
			}
		} catch (RuntimeException | IOException e) {
			MassifServer.LOG.warn("Massif: {}'s Massif sent what could not be read", name, e);
			bye("The server could not read what your Massif sent");
		}
	}

	private void hello(JsonObject o) {
		String key = o.has("key") ? o.get("key").getAsString() : "";
		if (!proves(key, challenge, o.has("proof") ? o.get("proof").getAsString() : "")) {
			bye("Your Massif could not prove who it is");
			return;
		}
		name = clean(o.has("name") ? o.get("name").getAsString() : "");
		whole = !o.has("whole") || o.get("whole").getAsBoolean();
		if (o.has("radius")) radius = Math.clamp(o.get("radius").getAsInt(), 2, 64);
		hash = sha256(key.toLowerCase(java.util.Locale.ROOT));
		Journal j = MassifServer.journal;
		UUID known = j.massifs.get(hash);
		if (known != null) {
			id = known;
			// A guest let in without a player's word stays one.
			confirmed = !known.equals(guest(hash));
			Journal.Member m = j.members.get(known);
			if (m != null && m.name != null) name = m.name;
			decide();
			return;
		}
		id = guest(hash);
		ServerPlayer claimed = server.getPlayerList().getPlayerByName(name);
		if (claimed != null) {
			// The player it names is here: they say whether it is theirs.
			code = random(4);
			confirmUntil = System.currentTimeMillis() + CONFIRM;
			stage = Stage.WAITING;
			json("wait", "why", "confirm");
			String address = channel.remoteAddress() instanceof java.net.InetSocketAddress a ? a.getAddress().getHostAddress() : "?";
			claimed.sendSystemMessage(Component.translatableWithFallback("massif.remote.confirm", "A Massif (from %s) asks to work here as you. %s", address,
				button("massif.remote.its_me", "[It's me]", "/massif-confirm " + code, 0x55FF55)));
			MassifServer.LOG.info("Massif: a Massif from {} asks to work here as {}; they are asked to confirm it", address, claimed.getPlainTextName());
		} else {
			queue();
		}
	}

	/** Who a Massif is that no player confirmed. */
	private static UUID guest(String hash) {
		return UUID.nameUUIDFromBytes(("massif:" + hash).getBytes(StandardCharsets.UTF_8));
	}

	private static String random(int bytes) {
		byte[] b = new byte[bytes];
		new SecureRandom().nextBytes(b);
		return HexFormat.of().formatHex(b);
	}

	/** Whether {@code proof} is the challenge signed by the holder of the public key {@code key} (all in hexadecimal). */
	static boolean proves(String key, String challenge, String proof) {
		try {
			byte[] k = HexFormat.of().parseHex(key);
			if (k.length != 32) return false;
			byte[] spec = Arrays.copyOf(ED25519, ED25519.length + 32);
			System.arraycopy(k, 0, spec, ED25519.length, 32);
			Signature s = Signature.getInstance("Ed25519");
			s.initVerify(KeyFactory.getInstance("Ed25519").generatePublic(new X509EncodedKeySpec(spec)));
			s.update(("massif-server:" + challenge).getBytes(StandardCharsets.UTF_8));
			return s.verify(HexFormat.of().parseHex(proof));
		} catch (GeneralSecurityException | IllegalArgumentException e) {
			return false;
		}
	}

	/** In, in the queue, or refused: an operator, or a player the admins allowed, gets in. */
	private void decide() {
		boolean admin = MassifServer.admin(server, this);
		Journal.Member m = MassifServer.journal.members.get(id);
		Boolean allowed = m == null ? null : m.allowed;
		if (admin || Boolean.TRUE.equals(allowed) || allowed == null && confirmed && MassifServer.journal.allowByDefault) letIn();
		else if (Boolean.FALSE.equals(allowed)) bye("The admins of this server do not let you work with Massif here");
		else queue();
	}

	private void queue() {
		if (waiting().size() >= QUEUE) {
			bye("Too many people already wait to work with Massif here");
			return;
		}
		stage = Stage.WAITING;
		confirmUntil = 0;
		since = System.currentTimeMillis();
		json("wait", "why", "queue");
		MassifServer.LOG.info("Massif: {} (#{}{}) waits to work with Massif here: /massif-allow {} to let them in", name, number, confirmed ? "" : ", unconfirmed", number);
		Component line = Component.translatableWithFallback(confirmed ? "massif.remote.knock" : "massif.remote.knock_unconfirmed",
			confirmed ? "%s waits to work with Massif here. %s %s %s" : "%s (not confirmed in the game) waits to work with Massif here. %s %s %s", name,
			button("massif.remote.let_in", "[Let in]", "/massif-allow " + number, 0x55FF55),
			button("massif.remote.as_viewer", "[As viewer]", "/massif-allow " + number + " viewer", 0x55FFFF),
			button("massif.remote.refuse", "[Refuse]", "/massif-deny " + number, 0xFF5555));
		for (ServerPlayer p : server.getPlayerList().getPlayers()) if (mayLetIn(server, p.getUUID(), p.getPlainTextName())) p.sendSystemMessage(line);
		knocks();
	}

	private static Component button(String key, String fallback, String command, int color) {
		return Component.translatableWithFallback(key, fallback).withStyle(s -> s.withColor(color).withUnderlined(true).withClickEvent(new ClickEvent.RunCommand(command)));
	}

	/** In: the land around them sent, in the dimension they are or left the game in, else at the world's spawn. */
	private void letIn() {
		// One at a time each, as their folder: a connection lost may not be known to be yet.
		for (Remote r : in()) if (r.id.equals(id)) r.bye("Your Massif joined again from elsewhere");
		stage = Stage.IN;
		Journal.Member m = MassifServer.journal.member(id, name);
		boolean admin = MassifServer.admin(server, this);
		json("in", "role", admin ? "owner" : m.viewer ? "viewer" : "editor");
		MassifServer.LOG.info("Massif: {} works with Massif here, through the server's port", name);
		locate();
		dir = server.getWorldPath(LevelResource.ROOT).resolve("massif").resolve("remote").resolve(id.toString());
		try {
			Link.delete(dir);
			Files.createDirectories(dir);
		} catch (IOException e) {
			throw new UncheckedIOException(e);
		}
		link = new Link(dir);
		ask();
		knocks();
	}

	/** Where the land is: around the player online, else where they left the game, else around the world's spawn. */
	private void locate() {
		ServerPlayer p = confirmed ? server.getPlayerList().getPlayer(id) : null;
		if (p != null) {
			dimension = p.level().dimension();
			at = p.chunkPosition();
			return;
		}
		Path data = server.getWorldPath(LevelResource.PLAYER_DATA_DIR).resolve(id + ".dat");
		if (confirmed && Files.isRegularFile(data)) {
			try {
				CompoundTag t = NbtIo.readCompressed(data, NbtAccounter.unlimitedHeap());
				ListTag pos = t.getListOrEmpty("Pos");
				ResourceKey<Level> dim = ResourceKey.create(Registries.DIMENSION, Identifier.parse(t.getStringOr("Dimension", "minecraft:overworld")));
				if (pos.size() == 3 && server.getLevel(dim) != null) {
					dimension = dim;
					at = new ChunkPos((int) Math.floor(pos.getDoubleOr(0, 0)) >> 4, (int) Math.floor(pos.getDoubleOr(2, 0)) >> 4);
					return;
				}
			} catch (IOException | RuntimeException e) {
				MassifServer.LOG.warn("Massif: where {} left the game could not be read", name, e);
			}
		}
		dimension = Level.OVERWORLD;
		net.minecraft.core.BlockPos spawn = server.overworld().getRespawnData().pos();
		at = new ChunkPos(spawn.getX() >> 4, spawn.getZ() >> 4);
	}

	private void ask() {
		asking = true;
		receiving = 0;
		CompoundTag m = Net.op("area");
		m.putBoolean("whole", whole);
		m.putInt("radius", radius);
		MassifServer.receive(this, m);
	}

	/** A file from the Massif, into the folder here: its exports, where it looks, its live changes. */
	private void took(String path, byte[] data) throws IOException {
		if (path.isEmpty() || path.startsWith("/") || path.contains("\\") || path.contains(":") || Arrays.asList(path.split("/")).contains("..")) throw new IOException("a path out of the folder: " + path);
		Path to = dir.resolve(path);
		String name = to.getFileName().toString();
		if (name.equals("sent.json") || name.equals("send.json")) {
			// Its folders named by name only: here, in this folder.
			JsonObject o = JsonParser.parseString(new String(data, StandardCharsets.UTF_8)).getAsJsonObject();
			for (String k : new String[] {"base", "sent"}) {
				JsonElement v = o.get(k);
				if (v != null && !v.isJsonNull()) o.addProperty(k, dir.resolve(Path.of(v.getAsString()).getFileName().toString()).toString());
			}
			data = o.toString().getBytes(StandardCharsets.UTF_8);
		}
		Files.createDirectories(to.getParent());
		Path tmp = to.resolveSibling(name + ".part");
		Files.write(tmp, data);
		Files.move(tmp, to, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
	}

	/** A Massif that may let people in answers one who waits: let in (editor or viewer), or not. */
	private void answer(JsonObject o) {
		if (!mayLetIn(server, id, name)) return;
		Remote r = waiting(o.get("id").getAsInt());
		if (r == null) return;
		JsonElement role = o.get("role");
		if (role == null || role.isJsonNull()) r.deny(name);
		else r.allow(role.getAsString().equals("viewer"), name);
	}

	// ------------------------------------------------------ the land --

	/** A batch of the land, written as region files of a world of its own; the last one in, sent over with the request. */
	private void land(CompoundTag m) {
		long seq = m.getLongOr("seq", 0);
		if (!asking || (receiving != 0 && receiving != seq)) return;
		receiving = seq;
		int sent = m.getIntOr("sent", 0), total = m.getIntOr("total", 0);
		boolean done = sent >= total;
		if (!done) {
			CompoundTag more = Net.op("more");
			more.putLong("seq", seq);
			MassifServer.receive(this, more);
		}
		ResourceKey<Level> dim = ResourceKey.create(Registries.DIMENSION, Identifier.parse(m.getStringOr("dimension", "minecraft:overworld")));
		int[] area = m.getIntArray("area").orElse(new int[4]);
		long[] at = m.getLongArray("at").orElse(new long[0]);
		ListTag chunks = m.getListOrEmpty("chunks");
		String folder = "world-" + seq;
		Path world = dir.resolve(folder);
		ServerLevel level = level();
		int minY = level.getMinY(), height = level.getHeight(), min = level.getMinSectionY(), max = level.getMaxSectionY();
		String title = server.getWorldData().getLevelName();
		PalettedContainerFactory factory = PalettedContainerFactory.create(server.registryAccess());
		Path region = DimensionType.getStorageFolder(dim, world).resolve("region");
		OUT.execute(() -> {
			try {
				Files.createDirectories(region);
				try (RegionFileStorage storage = RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dim, "chunk"), region, false)) {
					for (int k = 0; k < chunks.size() && k < at.length; k++) ((RegionFileStorageAccess) (Object) storage).massif$write(ChunkPos.unpack(at[k]), chunks.getCompoundOrEmpty(k));
				}
				JsonObject progress = new JsonObject();
				progress.addProperty("seq", seq);
				progress.addProperty("sent", sent);
				progress.addProperty("total", total);
				if (!done) {
					frame(FILE, filed("progress.json", progress.toString().getBytes(StandardCharsets.UTF_8)));
					return;
				}
				WorldBridge.levelDat(world, title, dim, minY, height);
				try (Stream<Path> files = Files.walk(world)) {
					for (Path f : files.filter(Files::isRegularFile).toList()) frame(FILE, filed(dir.relativize(f).toString().replace('\\', '/'), Files.readAllBytes(f)));
				}
				frame(DELETE, "progress.json".getBytes(StandardCharsets.UTF_8));
				Link.Request r = new Link.Request(seq, folder, dim.identifier().getPath(), area, SharedConstants.getCurrentVersion().name());
				frame(FILE, filed("request.massiflink", GSON.toJson(r).getBytes(StandardCharsets.UTF_8)));
				server.execute(() -> landed(new Link.Request(seq, world.toString(), r.dimension(), area, r.version()), new Diff(factory, dim, area, min, max)));
			} catch (IOException | RuntimeException e) {
				MassifServer.LOG.error("Massif: the land for {}'s Massif could not be written", name, e);
				server.execute(() -> bye("The server could not send the land: " + e.getMessage()));
			}
		});
	}

	/** The land is with the Massif: its changes come back from now on, and live collab is on. */
	private void landed(Link.Request r, Diff d) {
		if (stage != Stage.IN) return;
		asking = false;
		request = r;
		diff = d;
		handled = 0;
		CompoundTag m = Net.op("collab");
		m.putBoolean("on", true);
		MassifServer.receive(this, m);
	}

	/** Each tick: where it looks, its live changes and its exports taken, and the others' Massifs told. */
	private void tick() {
		long now = System.currentTimeMillis();
		if (stage == Stage.HELLO && now - since > HELLO) {
			bye("Your Massif did not say who it is");
			return;
		}
		if (stage == Stage.WAITING && confirmUntil != 0 && now > confirmUntil) {
			// Not confirmed in time: an editor lets them in, or not.
			code = null;
			queue();
		}
		if (stage != Stage.IN || link == null) return;
		if (asking && receiving != 0 && link.cancelled(receiving)) asking = false;
		Link.View view = link.view();
		if (view != told && (view == null || now - viewAt >= 200)) {
			told = view;
			viewAt = now;
			CompoundTag m = Net.op("view");
			m.putIntArray("view", pack(view));
			if (view != null && view.limit() != null) {
				m.putInt("every", view.every());
				m.putInt("limit", view.limit());
			}
			MassifServer.receive(this, m);
		}
		if (request == null) return;
		if (now - liveAt >= 1000) {
			liveAt = now;
			file("live.on", new byte[0]);
		}
		try {
			for (Link.Out out : link.liveOut()) {
				CompoundTag m = Net.op("live");
				m.putLong("seq", out.seq());
				m.putByteArray("data", out.data());
				MassifServer.receive(this, m);
			}
		} catch (IOException e) {
			MassifServer.LOG.warn("Massif: {}'s live changes could not be read", name, e);
		}
		if (now - peersAt >= 200) {
			peersAt = now;
			seen.values().removeIf(o -> now - o.get("time").getAsLong() > Link.VIEW_ALIVE);
			JsonArray peers = new JsonArray();
			seen.values().forEach(peers::add);
			file("peers.json", peers.toString().getBytes(StandardCharsets.UTF_8));
		}
		if (busy) return;
		Link.Sent sent = link.sent();
		if (sent == null || sent.seq() != request.seq() || sent.n() <= handled) return;
		// Each send in turn: a send holds only what changed since the one before.
		Link.Sent next = sent.n() == handled + 1 ? sent : link.sent(request.seq(), handled + 1);
		Link.Sent of = next != null ? next : sent;
		handled = Math.max(handled, of.n());
		busy = true;
		Diff d = diff;
		long seq = request.seq();
		CompletableFuture.supplyAsync(() -> {
			try {
				return d.next(of);
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, OUT).whenCompleteAsync((changes, error) -> {
			busy = false;
			if (stage != Stage.IN) return;
			if (error != null) {
				MassifServer.LOG.error("Massif: {}'s change could not be read", name, error);
				say("The server could not read your change: " + error.getMessage());
				return;
			}
			for (CompoundTag m : Diff.writes(changes, seq, of.n())) MassifServer.receive(this, m);
		}, server);
	}

	/** The connection closed. */
	private void closed() {
		if (stage == Stage.GONE) {
			all.remove(this);
			return;
		}
		Stage was = stage;
		stage = Stage.GONE;
		gone(was);
	}

	private void gone(Stage was) {
		all.remove(this);
		if (was == Stage.IN) {
			MassifServer.left(this);
			MassifServer.LOG.info("Massif: {}'s Massif left", name);
		}
		if (was == Stage.WAITING) knocks();
	}

	// ------------------------------------------------------ the queue --

	/** Whether someone may let others in: an operator, or an editor. */
	static boolean mayLetIn(MinecraftServer server, UUID id, String name) {
		Journal j = MassifServer.journal;
		if (j == null) return false;
		boolean admin = MassifServer.admin(server, new net.minecraft.server.players.NameAndId(id, name));
		return admin || j.allowed(id, false) && !j.viewer(id, false) && j.members.containsKey(id);
	}

	static List<Remote> waiting() {
		return all.stream().filter(r -> r.stage == Stage.WAITING && r.confirmUntil == 0).toList();
	}

	/** One who waits, by their number or their name. */
	static Remote waiting(String who) {
		for (Remote r : waiting()) if (String.valueOf(r.number).equals(who) || r.name.equalsIgnoreCase(who)) return r;
		return null;
	}

	private static Remote waiting(int number) {
		return waiting(String.valueOf(number));
	}

	/** Let in, as an editor or a viewer, and known from now on. */
	void allow(boolean viewer, String by) {
		Journal j = MassifServer.journal;
		Journal.Member m = j.member(id, name);
		m.allowed = true;
		m.viewer = viewer && !MassifServer.admin(server, this);
		j.massifs.put(hash, id);
		j.save();
		MassifServer.LOG.info("Massif: {} let {} in as {}", by, name, m.viewer ? "a viewer" : "an editor");
		letIn();
	}

	void deny(String by) {
		MassifServer.LOG.info("Massif: {} refused {}", by, name);
		bye("Refused by " + by);
	}

	/** The player it named says it is theirs: known by its key from now on. */
	static boolean confirm(ServerPlayer p, String code) {
		for (Remote r : all) {
			if (r.stage != Stage.WAITING || r.code == null || !r.code.equalsIgnoreCase(code) || !r.name.equalsIgnoreCase(p.getPlainTextName())) continue;
			r.code = null;
			r.confirmUntil = 0;
			r.id = p.getUUID();
			r.name = p.getPlainTextName();
			r.confirmed = true;
			MassifServer.journal.massifs.put(r.hash, r.id);
			MassifServer.journal.save();
			MassifServer.LOG.info("Massif: {} confirmed their Massif", r.name);
			r.decide();
			return true;
		}
		return false;
	}

	/** Those who wait, told to the Massifs in that may let them in. */
	private static void knocks() {
		JsonArray list = new JsonArray();
		for (Remote r : waiting()) {
			JsonObject o = new JsonObject();
			o.addProperty("id", r.number);
			o.addProperty("name", r.name);
			o.addProperty("confirmed", r.confirmed);
			list.add(o);
		}
		JsonObject o = new JsonObject();
		o.addProperty("t", "knocks");
		o.add("list", list);
		for (Remote r : in()) if (mayLetIn(r.server, r.id, r.name)) r.json(o);
	}

	// -------------------------------------------------------- for all --

	static List<Remote> in() {
		return all.stream().filter(r -> r.stage == Stage.IN).toList();
	}

	static void tickAll(MinecraftServer server) {
		for (Remote r : new ArrayList<>(all)) r.tick();
	}

	static void stopped() {
		for (Remote r : new ArrayList<>(all)) r.bye("The server stopped");
		all.clear();
	}

	/** A name as commands take it: letters, digits and {@code _ . -}, 24 at most. */
	static String clean(String name) {
		String n = name.trim().replaceAll("[^A-Za-z0-9_.-]+", "_");
		if (n.length() > 24) n = n.substring(0, 24);
		return n.isEmpty() || n.equals("_") ? "Massif" : n;
	}

	private static String sha256(String text) {
		try {
			return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8)));
		} catch (NoSuchAlgorithmException e) {
			throw new IllegalStateException(e);
		}
	}

	/** A view in sixteenths of a block, as {@code Bridge.Seen} packs it (not loaded on a dedicated server). */
	static int[] pack(Link.View v) {
		if (v == null) return new int[0];
		double[] more = v.area() != null && v.area().length == 4 ? v.area() : v.center() != null ? v.center() : new double[0];
		return Stream.of(v.eye(), v.target(), more).flatMapToDouble(Arrays::stream).mapToInt(d -> (int) Math.round(Math.clamp(d, -1e8, 1e8) * 16)).toArray();
	}

	static Link.View unpack(int[] p) {
		if (p.length != 6 && p.length != 9 && p.length != 10) return null;
		double[] d = Arrays.stream(p).mapToDouble(i -> i / 16.0).toArray();
		return new Link.View(Arrays.copyOfRange(d, 0, 3), Arrays.copyOfRange(d, 3, 6), d.length == 10 ? Arrays.copyOfRange(d, 6, 10) : null, 0, null, d.length == 9 ? Arrays.copyOfRange(d, 6, 9) : null);
	}
}
