package massif.mod;

import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.attribute.EnvironmentAttributes;
import com.google.gson.JsonObject;
import com.google.gson.JsonArray;
import massif.mod.mixin.RegionFileStorageAccess;
import net.minecraft.world.phys.Vec3;
import net.minecraft.client.renderer.SubmitNodeCollector;
import com.mojang.blaze3d.vertex.PoseStack;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.ProcessBuilder.Redirect;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.stream.Stream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.server.IntegratedServer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.storage.LevelResource;
import net.minecraft.world.phys.AABB;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The live link between the world being played and Massif, in singleplayer as on a server with Massif's mod (see
 * {@link MassifServer}). G asks the server for the land around the player, which the game writes as a world of its
 * own for Massif to open (or a Massif linked already moves to it); from then on each change made in Massif comes
 * back as it is made, and is either sent to the server at once (Live), written there, outlined for everyone in the
 * player's colour and logged, or shown to the player only, outlined, until Apply or Discard (Preview).
 */
public final class Bridge {
	private static final Logger LOG = LoggerFactory.getLogger("massif");
	/** Blocks sent to the server per message: a larger change goes in parts, logged as one. */
	static final int PART = 500_000;
	private static final long FLASH = 3000;
	private static final ExecutorService DIFFS = Executors.newSingleThreadExecutor(r -> {
		Thread t = new Thread(r, "Massif link");
		t.setDaemon(true);
		return t;
	});

	enum Mode { LIVE, PREVIEW }

	/** What the server says of the player: whether they may link, are an admin, their colour, and how many of their changes they can undo and redo. */
	record Standing(boolean allowed, boolean admin, boolean viewer, int color, int undos, int redos) {}

	/** What changed, outlined for a while in the colour of whoever changed it. */
	record Flash(List<AABB> boxes, int color, long until) {}

	static Bridge current;
	/** Null until a server with Massif's mod says it. */
	static Standing standing;
	static final List<Flash> flashes = new ArrayList<>();

	/**
	 * Another player's Massif, as the server relays where it looks: drawn as one's own, in their colour and name, gone
	 * once not heard of for {@link Link#VIEW_ALIVE} (Massif says it every two seconds).
	 */
	static final class Seen {
		final Eye eye = new Eye();
		Link.View view;
		String name;
		int color;
		long time;

		/** A view in sixteenths of a block: the eye, the point looked at, and the 2D map's area (10 numbers) or a 3D view's middle (9); none for Massif closed. */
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

	/** The other players' Massifs, by player. */
	static final Map<java.util.UUID, Seen> seen = new HashMap<>();
	/** Massif, as the game launched it: told of a new request through the file while it runs. */
	// shortcut: a Massif launched before the game restarted is not known, so G launches another; look for it by its process when that matters.
	private static Process massif;
	private static Boolean pauseOnLostFocus;

	/** The world (a singleplayer save, or a server's address) and the dimension the link is for. */
	final String world;
	final ResourceKey<Level> dimension;
	final Link link;
	private final Eye eye = new Eye();
	/** The view last told to the server, and when. */
	private Link.View told;
	private long toldAt;
	Link.Request request;
	/** The land asked of the server and not all in yet, and its request once its first chunks came (0 before). */
	boolean asking;
	private long receiving;
	private Diff diff;
	private int[] limits;
	Mode mode = Mode.LIVE;
	/** Whether the land asked for starts Massif once it is in. */
	private boolean boot;
	/** What changes in the world comes into Massif (the Sync switch): the server sends the chunks changed, written into the land Massif follows. */
	boolean sync;
	/** The game's time of day and weather go to Massif (the Event sync switch), and when they were last written. */
	boolean events;
	private long eventsAt;
	/** The Live collab switch: each change of Massif's map goes to the others' Massifs through the server. */
	boolean collab;
	private long collabAt;
	/** Names what comes in, in order, after anything a game before left. */
	private long liveIn = System.currentTimeMillis();
	/** The last send taken, and the highest. */
	private Link.Sent last;
	long handled;
	/** The Undo presses less the Redo ones asked of Massif for this request ({@code history.json}). */
	long back;
	/** Set by {@link #step}, for the one {@link #receive} its diff arrives in: it may cross back into blocks already written for real (past the last Apply), which must then be written for real again, not previewed once more. */
	private boolean historyMove;
	/** Massif's height pack as last seen ({@code overworld.json}), and whether it is known yet. */
	private String pack;
	private boolean packKnown;
	boolean busy, rejoin;
	Component status = Component.empty();
	/** The preview: what the player sees, and what the world holds there; and its biomes, as Massif wrote them. */
	final Map<Long, BlockState> preview = new HashMap<>(), under = new HashMap<>();
	private final Map<Long, Map<Integer, Tag>> previewBiomes = new HashMap<>();
	private List<AABB> previewBoxes = List.of();

	private Bridge(String world, ResourceKey<Level> dimension, Path dir) {
		this.world = world;
		this.dimension = dimension;
		this.link = new Link(dir);
	}

	/** The options of the Options screen. */
	static final String OPEN_MASSIF = "openMassif", IMPORT_ALWAYS = "importEveryTime";

	/** An option as set; never set, Massif opens with the menu and the land is imported once. */
	static boolean option(Minecraft mc, String name) {
		return Link.option(mc.gameDirectory.toPath().resolve("config"), name, name.equals(OPEN_MASSIF));
	}

	/**
	 * G: the link's screen. The server is asked for the land around the player the first time in a world, and Massif
	 * started on it; the options turn that off, or ask for the land on every opening, unless a preview waits.
	 */
	static void open(Minecraft mc) {
		Bridge b = here(mc);
		if (b == null) return;
		boolean start = option(mc, OPEN_MASSIF);
		if (b.preview.isEmpty() && (option(mc, IMPORT_ALWAYS) || start && b.request == null)) b.request(mc, false, start);
		Players.open(b.link.dir);
		Compat.setScreen(mc, new BridgeScreen(b));
	}

	/** The import keys: the land around the player, or all the world's, imported and Massif started on it. */
	static void importKey(Minecraft mc, boolean whole) {
		Bridge b = here(mc);
		if (b == null || b.asking || b.busy) return;
		Players.open(b.link.dir);
		b.request(mc, whole);
		mc.player.sendOverlayMessage(b.status);
	}

	/** The link for the world and dimension played, made if need be; null where there can be none. */
	static Bridge here(Minecraft mc) {
		LocalPlayer player = mc.player;
		if (player == null) return null;
		if (!Net.served.getAsBoolean()) {
			player.sendOverlayMessage(Component.translatable("massif.no_server"));
			return null;
		}
		String world = worldOf(mc);
		ResourceKey<Level> dimension = player.level().dimension();
		if (current == null || !current.world.equals(world) || !current.dimension.equals(dimension)) {
			current = new Bridge(world, dimension, mc.gameDirectory.toPath().resolve("massif-link"));
		}
		return current;
	}

	/** The world played: the save folder in singleplayer, the server's address in multiplayer. */
	static String worldOf(Minecraft mc) {
		IntegratedServer server = mc.getSingleplayerServer();
		if (server != null) return server.getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize().toString();
		return mc.getCurrentServer() != null ? mc.getCurrentServer().ip : "";
	}

	static void toServer(CompoundTag m) {
		if (Net.served.getAsBoolean()) Net.toServer.accept(new Net.ToServer(m));
	}

	/** Asks the server for the land around the player, for Massif; the server says if the player may not. */
	void request(Minecraft mc) {
		request(mc, false);
	}

	/** Asks the server for the land around the player, or ({@code whole}) all the world's, for Massif. */
	void request(Minecraft mc, boolean whole) {
		request(mc, whole, true);
	}

	private void request(Minecraft mc, boolean whole, boolean start) {
		if (busy || asking || mc.player == null) return;
		boot = start;
		discardPreview(mc);
		asking = true;
		receiving = 0;
		status = Component.translatable("massif.status.asking");
		CompoundTag m = Net.op("area");
		m.putBoolean("whole", whole);
		m.putBoolean("sync", sync);
		// The land Massif has already: the server sends into it only what is new or changed.
		if (request != null && Files.isDirectory(Path.of(request.world()))) m.putLong("keep", request.seq());
		toServer(m);
	}

	/** What the server says (see {@link MassifServer}), on the game's thread. */
	static void fromServer(Minecraft mc, CompoundTag m) {
		if (SelfTest.ON) SelfTest.heard(mc, m);
		switch (m.getStringOr("op", "")) {
			case "state" -> {
				standing = new Standing(m.getBooleanOr("allowed", false), m.getBooleanOr("admin", false), m.getBooleanOr("viewer", false), m.getIntOr("color", 0xFFFFFF), m.getIntOr("undos", 0), m.getIntOr("redos", 0));
				writeStanding(mc);
				if (current != null && !standing.allowed()) current.asking = false;
				Component said = m.get("said") == null ? null : ComponentSerialization.CODEC.parse(NbtOps.INSTANCE, m.get("said")).result().orElse(null);
				if (said == null) return;
				if (current != null) current.say(mc, said);
				else if (mc.player != null) mc.player.sendOverlayMessage(said);
			}
			case "chunks" -> {
				if (current != null) current.land(mc, m);
			}
			case "synced" -> {
				if (current != null) current.synced(mc, m);
			}
			case "live" -> {
				if (current != null) current.liveCame(m);
			}
			case "eye" -> {
				java.util.UUID who;
				try {
					who = java.util.UUID.fromString(m.getStringOr("player", ""));
				} catch (IllegalArgumentException e) {
					return;
				}
				Link.View v = Seen.unpack(m.getIntArray("view").orElse(new int[0]));
				if (v == null) {
					seen.remove(who);
					return;
				}
				Seen s = seen.computeIfAbsent(who, k -> new Seen());
				s.view = v;
				s.name = m.getStringOr("name", "");
				s.color = m.getIntOr("color", 0xFFFFFF);
				s.time = System.currentTimeMillis();
			}
			case "invited" -> {
				if (mc.player == null) break;
				Component join = Component.translatable("massif.invite.join").withStyle(s -> s.withColor(0x55FF55).withUnderlined(true).withClickEvent(new net.minecraft.network.chat.ClickEvent.RunCommand("/massif collab on")));
				mc.player.sendSystemMessage(Component.translatable(m.getBooleanOr("viewer", false) ? "massif.invite.got_viewer" : "massif.invite.got", m.getStringOr("by", ""), join));
			}
			case "flash" -> flashes.add(new Flash(boxes(m.getIntArray("boxes").orElse(new int[0])), m.getIntOr("color", 0xFFFFFF), System.currentTimeMillis() + FLASH));
			case "admin" -> {
				AdminScreen.data = m;
				if (Compat.screen(mc) instanceof AdminScreen admin) admin.refresh();
			}
			default -> {}
		}
	}

	/**
	 * A batch of the land from the server, written as region files of a world for Massif ({@code world-<seq>} in the
	 * link's folder), the next asked for at once; the last done, Massif is asked to open it.
	 */
	private void land(Minecraft mc, CompoundTag m) {
		long seq = m.getLongOr("seq", 0);
		if (!asking || (receiving != 0 && receiving != seq) || mc.level == null) return;
		receiving = seq;
		int sent = m.getIntOr("sent", 0), total = m.getIntOr("total", 0);
		boolean done = sent >= total;
		if (!done) {
			CompoundTag more = Net.op("more");
			more.putLong("seq", seq);
			toServer(more);
		}
		status = Component.translatable("massif.status.receiving", sent, total);
		ResourceKey<Level> dim = ResourceKey.create(Registries.DIMENSION, Identifier.parse(m.getStringOr("dimension", "minecraft:overworld")));
		int[] area = m.getIntArray("area").orElse(new int[4]);
		long[] at = m.getLongArray("at").orElse(new long[0]);
		ListTag chunks = m.getListOrEmpty("chunks");
		Path world = link.dir.resolve("world-" + seq);
		ClientLevel level = mc.level;
		int minY = level.getMinY(), height = level.getHeight(), min = level.getMinSectionY(), max = level.getMaxSectionY();
		String name = mc.getSingleplayerServer() != null ? mc.getSingleplayerServer().getWorldData().getLevelName() : mc.getCurrentServer() != null ? mc.getCurrentServer().name : "Minecraft";
		PalettedContainerFactory factory = PalettedContainerFactory.create(level.registryAccess());
		Path region = DimensionType.getStorageFolder(dim, world).resolve("region");
		CompletableFuture.runAsync(() -> {
			try {
				Files.createDirectories(region);
				try (RegionFileStorage storage = RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dim, "chunk"), region, false)) {
					for (int k = 0; k < chunks.size() && k < at.length; k++) ((RegionFileStorageAccess) (Object) storage).massif$write(ChunkPos.unpack(at[k]), chunks.getCompoundOrEmpty(k));
				}
				if (done) levelDat(world, name, dim, minY, height);
				link.progress(seq, sent, total, done);
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((v, error) -> {
			if (error != null) {
				asking = false;
				fail(error);
				return;
			}
			if (!done || receiving != seq) return;
			Link.Request r = new Link.Request(seq, world.toString(), dim.identifier().getPath(), area, SharedConstants.getCurrentVersion().name());
			try {
				link.write(r);
			} catch (IOException e) {
				asking = false;
				fail(e);
				return;
			}
			asking = false;
			// Whole world asked again: the new and changed chunks went into the land Massif follows, its sends go on.
			if (request != null && request.seq() == seq && diff != null) {
				request = r;
				diff.area(area);
				status = Component.translatable("massif.status.refreshed", total);
				if (boot && (massif == null || !massif.isAlive())) launch(mc);
				return;
			}
			request = r;
			diff = new Diff(factory, dim, area, min, max);
			limits = new int[] {min, max};
			last = null;
			handled = 0;
			back = 0;
			packKnown = false;
			if (boot) launch(mc);
			else status = Component.translatable(massif != null && massif.isAlive() ? "massif.status.asked" : "massif.status.imported");
		}, mc);
	}

	/** The Live collab switch. World sync goes off with it: what the others draw comes as drawn, not back from the world. */
	void collab(boolean on) {
		if (on && sync) sync(false);
		collab = on;
		try {
			if (on) link.liveClear();
			else link.liveOff();
		} catch (IOException e) {
			fail(e);
		}
		CompoundTag m = Net.op("collab");
		m.putBoolean("on", on);
		toServer(m);
	}

	/** While Live collab is on: Massif told so, and its changes sent on in order. */
	private void tellLive() {
		if (!collab) return;
		try {
			long now = System.currentTimeMillis();
			if (now - collabAt >= 1000) {
				collabAt = now;
				link.liveOn();
			}
			for (Link.Out out : link.liveOut()) {
				CompoundTag m = Net.op("live");
				m.putLong("seq", out.seq());
				m.putByteArray("data", out.data());
				toServer(m);
			}
		} catch (IOException e) {
			fail(e);
		}
	}

	/** A change from the server: another's for Massif to put in, or one's own come back, which it is told. */
	private void liveCame(CompoundTag m) {
		if (!collab) return;
		try {
			if (m.getBooleanOr("own", false)) link.liveIn(++liveIn, m.getLongOr("seq", 0), null);
			else link.liveIn(++liveIn, 0, m.getByteArray("data").orElse(new byte[0]));
		} catch (IOException e) {
			fail(e);
		}
	}

	/** The Sync switch: what changes in the world comes into Massif, or no longer. */
	void sync(boolean on) {
		sync = on;
		CompoundTag m = Net.op("sync");
		m.putBoolean("on", on);
		toServer(m);
	}

	/**
	 * Chunks the world changed since the last beat (see {@code MassifServer.heartbeat}), written into the land Massif
	 * follows ({@code world-<seq>}): Massif reads them again into its map (see {@code game_sync.rs}).
	 */
	private void synced(Minecraft mc, CompoundTag m) {
		long seq = m.getLongOr("seq", 0);
		if (request == null || request.seq() != seq || !sync) return;
		long[] at = m.getLongArray("at").orElse(new long[0]);
		ListTag chunks = m.getListOrEmpty("chunks");
		// The last of Massif's sends the world had whole then: Massif leaves out a chunk older than what it sent it since.
		long upTo = m.getLongOr("n", -1);
		Path region = DimensionType.getStorageFolder(dimension, Path.of(request.world())).resolve("region");
		CompletableFuture.runAsync(() -> {
			try (RegionFileStorage storage = RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dimension, "chunk"), region, false)) {
				for (int k = 0; k < chunks.size() && k < at.length; k++) {
					CompoundTag chunk = chunks.getCompoundOrEmpty(k);
					if (upTo >= 0) chunk.putLong("MassifSend", upTo);
					((RegionFileStorageAccess) (Object) storage).massif$write(ChunkPos.unpack(at[k]), chunk);
				}
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((v, error) -> {
			if (error != null) fail(error);
			else status = Component.translatable("massif.status.synced", at.length);
		}, mc);
	}

	/** What Massif's import reads of a world's level.dat: its name, version, and the dimension's height as the game has it. */
	private static void levelDat(Path world, String name, ResourceKey<Level> dimension, int minY, int height) throws IOException {
		CompoundTag type = new CompoundTag(), dim = new CompoundTag(), dims = new CompoundTag(), gen = new CompoundTag(), version = new CompoundTag(), data = new CompoundTag(), root = new CompoundTag();
		type.putInt("min_y", minY);
		type.putInt("height", height);
		dim.put("type", type);
		dims.put(dimension.identifier().toString(), dim);
		gen.put("dimensions", dims);
		version.putString("Name", SharedConstants.getCurrentVersion().name());
		data.putString("LevelName", name);
		data.putInt("DataVersion", SharedConstants.getCurrentVersion().dataVersion().version());
		data.put("Version", version);
		data.put("WorldGenSettings", gen);
		root.put("Data", data);
		NbtIo.writeCompressed(root, world.resolve("level.dat"));
	}

	/** Massif opened on the request, unless it runs already (it sees the request change). */
	void launch(Minecraft mc) {
		if (request == null) return;
		if (massif != null && massif.isAlive()) {
			status = Component.translatable("massif.status.asked");
			return;
		}
		Path exe = Link.massif(mc.gameDirectory.toPath().resolve("config"));
		if (exe == null) {
			status = Component.translatable("massif.status.no_massif");
			return;
		}
		try {
			massif = new ProcessBuilder(exe.toString(), link.requestFile().toString()).directory(exe.getParent().toFile()).redirectErrorStream(true).redirectOutput(Redirect.DISCARD).start();
			status = Component.translatable("massif.status.opening");
		} catch (IOException e) {
			fail(e);
		}
	}

	/** The eyes, each frame: the other players', and one's own while linked. */
	static void eyes(Minecraft mc, Vec3 cam, PoseStack pose, SubmitNodeCollector nodes) {
		if (mc.level == null) return;
		seen.values().forEach(s -> s.eye.draw(mc, cam, pose, nodes));
		if (current != null && current.request != null) current.eye.draw(mc, cam, pose, nodes);
	}

	static void tickAll(Minecraft mc) {
		if (mc.level == null) {
			// At the title screen: the player's own pause setting again.
			if (pauseOnLostFocus != null) mc.options.pauseOnLostFocus = pauseOnLostFocus;
			pauseOnLostFocus = null;
			Players.gone();
			return;
		}
		highlight();
		Players.ticked(mc);
		long now = System.currentTimeMillis();
		seen.values().removeIf(s -> now - s.time > Link.VIEW_ALIVE);
		seen.values().forEach(s -> s.eye.set(s.view, s.name, s.color));
		if (current != null) current.tick(mc);
	}

	private void tick(Minecraft mc) {
		// Cancelled in Massif: the server is asked for no more; what came is kept, and asked for again only if missing.
		if (asking && receiving != 0 && link.cancelled(receiving)) {
			asking = false;
			say(mc, Component.translatable("massif.status.cancelled"));
		}
		if (request == null) return;
		// The game keeps running beside Massif's window, so that its changes show as they are made.
		if (pauseOnLostFocus == null) {
			pauseOnLostFocus = mc.options.pauseOnLostFocus;
			mc.options.pauseOnLostFocus = false;
		}
		if (!previewBoxes.isEmpty()) draw(previewBoxes, color(), 1);
		Link.View view = link.view();
		eye.set(view, mc.player.getName().getString(), color());
		tell(view);
		tellEvents(mc);
		tellLive();
		tellPeers();
		int[] to = link.teleport();
		if (to != null) {
			CompoundTag tp = Net.op("teleport");
			tp.putInt("x", to[0]);
			tp.putInt("z", to[1]);
			toServer(tp);
		}
		if (busy || !worldOf(mc).equals(world) || !mc.level.dimension().equals(dimension)) return;
		int[] now = {mc.level.getMinSectionY(), mc.level.getMaxSectionY()};
		boolean taller = now[0] != limits[0] || now[1] != limits[1];
		if (taller) {
			// Rejoined with Massif's height: what was held back past the old limits comes now.
			limits = now;
			diff.limits(now[0], now[1]);
			if (last != null) {
				receive(mc, null);
				return;
			}
		}
		Link.Sent sent = link.sent();
		if (sent != null && sent.seq() == request.seq() && sent.n() > handled) {
			// Each send in turn: a send holds only what changed since the one before.
			Link.Sent next = sent.n() == handled + 1 ? sent : link.sent(request.seq(), handled + 1);
			receive(mc, next != null ? next : sent);
		}
	}

	/** The sky, fog, clouds and light as the game draws them at the eyes now, and the time its clouds drift by. */
	// shortcut: no sunrise glow or lightning flash; send SUNRISE_SUNSET_COLOR when that shows.
	private static JsonObject colors(Minecraft mc) {
		var probe = mc.gameRenderer.mainCamera().attributeProbe();
		JsonObject o = new JsonObject();
		var sky = probe.getValue(EnvironmentAttributes.SKY_COLOR, 1);
		var fog = probe.getValue(EnvironmentAttributes.FOG_COLOR, 1);
		var clouds = probe.getValue(EnvironmentAttributes.CLOUD_COLOR, 1);
		o.add("sky", array(sky.x(), sky.y(), sky.z()));
		o.add("fog", array(fog.x(), fog.y(), fog.z()));
		o.add("clouds", array(clouds.x(), clouds.y(), clouds.z(), clouds.w()));
		o.addProperty("cloud_height", probe.getValue(EnvironmentAttributes.CLOUD_HEIGHT, 1));
		o.addProperty("game_time", mc.level.getGameTime());
		// The game's brightness setting, as its light map bends it; night vision lights everything.
		var tint = probe.getValue(EnvironmentAttributes.SKY_LIGHT_COLOR, 1);
		float factor = probe.getValue(EnvironmentAttributes.SKY_LIGHT_FACTOR, 1);
		float gamma = mc.player != null && mc.player.hasEffect(MobEffects.NIGHT_VISION) ? 1000 : mc.options.gamma().get().floatValue();
		o.add("light", array(bright(tint.x() * factor, gamma), bright(tint.y() * factor, gamma), bright(tint.z() * factor, gamma)));
		return o;
	}

	private static float bright(float v, float gamma) {
		float bent = 1 - (float) Math.pow(1 - Math.clamp(v, 0, 1), 4);
		return Math.clamp(v + (bent - v) * gamma, 0.05f, 1);
	}

	private static JsonArray array(float... values) {
		JsonArray a = new JsonArray();
		for (float v : values) a.add(v);
		return a;
	}

	/** The time and weather, written for Massif once a second while Event sync is on: unwritten, they lapse. */
	private void tellEvents(Minecraft mc) {
		long now = System.currentTimeMillis();
		if (!events || now - eventsAt < 1000) return;
		eventsAt = now;
		try {
			link.events(colors(mc), mc.level.getDefaultClockTime() % 24000, mc.level.getRainLevel(1), mc.level.getThunderLevel(1));
		} catch (IOException e) {
			fail(e);
		}
	}

	/**
	 * For Massif: the player's role on the server ({@code owner} for an admin, {@code editor}, {@code viewer}) and
	 * whether others play here (a server, or a world opened to LAN), where sessions go through the game.
	 */
	private static void writeStanding(Minecraft mc) {
		if (standing == null) return;
		IntegratedServer server = mc.getSingleplayerServer();
		com.google.gson.JsonObject o = new com.google.gson.JsonObject();
		o.addProperty("role", standing.admin() ? "owner" : standing.viewer() ? "viewer" : "editor");
		o.addProperty("multiplayer", server == null || server.isPublished());
		try {
			Path dir = mc.gameDirectory.toPath().resolve("massif-link");
			Files.createDirectories(dir);
			Link.writeWhole(dir.resolve("standing.json"), o.toString());
		} catch (IOException e) {
			LOG.warn("Massif: standing not written", e);
		}
	}

	/** The others' Massifs as the server relays them ({@link #seen}), for Massif to draw, five times a second. */
	private long peersAt;

	private void tellPeers() {
		long now = System.currentTimeMillis();
		if (now - peersAt < 200) return;
		peersAt = now;
		com.google.gson.JsonArray all = new com.google.gson.JsonArray();
		for (Seen s : seen.values()) {
			if (s.view == null) continue;
			com.google.gson.JsonObject view = new com.google.gson.Gson().toJsonTree(s.view).getAsJsonObject();
			com.google.gson.JsonObject o = new com.google.gson.JsonObject();
			o.addProperty("name", s.name);
			o.addProperty("color", s.color);
			o.add("view", view);
			all.add(o);
		}
		try {
			Link.writeWhole(link.dir.resolve("peers.json"), all.toString());
		} catch (IOException e) {
			fail(e);
		}
	}

	/** Where Massif looks, told to the server for the other players to see, five times a second at most; and once that it is closed. */
	private void tell(Link.View view) {
		long now = System.currentTimeMillis();
		if (view == told || view != null && now - toldAt < 200) return;
		told = view;
		toldAt = now;
		CompoundTag m = Net.op("view");
		m.putIntArray("view", Seen.pack(view));
		// Massif's pace for what comes back to it.
		if (view != null && view.limit() != null) {
			m.putInt("every", view.every());
			m.putInt("limit", view.limit());
		}
		toServer(m);
	}

	/** A send taken, or ({@code sent} null) what the sends held past the world's old limits. */
	private void receive(Minecraft mc, Link.Sent sent) {
		busy = true;
		if (sent != null) {
			last = sent;
			handled = Math.max(handled, sent.n());
		}
		Link.Sent of = last;
		Diff d = diff;
		CompletableFuture.supplyAsync(() -> {
			try {
				long t = System.nanoTime();
				Diff.Changes changes = sent == null ? d.again() : d.next(sent);
				LOG.info("Massif send {}: {} blocks, biomes of {} chunks changed, found in {} ms", of.n(), changes.blocks(), changes.biomes().size(), (System.nanoTime() - t) / 1_000_000);
				return changes;
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((changes, error) -> {
			busy = false;
			if (error != null) {
				fail(error);
				return;
			}
			height(mc, of);
			// An Undo/Redo past the last Apply reaches blocks already written for real, with nothing left in the preview
			// to unwind: write it for real again, the same as Live, rather than opening a fresh, never-applied preview.
			boolean applied = historyMove && preview.isEmpty() && previewBiomes.isEmpty();
			historyMove = false;
			if (mode == Mode.PREVIEW && !applied) {
				if (!changes.isEmpty()) addPreview(mc, changes);
			} else {
				// Even with nothing to write: the server then knows the world has this send (see MassifServer.written).
				send(changes, of.n());
			}
		}, mc);
	}

	/** A change for the server to write and log, in parts of {@link #PART} blocks that it logs as one: Massif's sends up to {@code upTo} once written. */
	private void send(Diff.Changes c, long upTo) {
		int n = c.blocks(), parts = Math.max(1, (n + PART - 1) / PART);
		for (int i = 0; i < parts; i++) {
			int from = i * PART, to = Math.min(n, from + PART);
			int[] states = new int[to - from];
			for (int k = from; k < to; k++) states[k - from] = Block.getId(c.state()[k]);
			CompoundTag m = Net.op("write");
			m.putLong("seq", request.seq());
			m.putLong("n", upTo);
			m.putBoolean("first", i == 0);
			m.putBoolean("more", i < parts - 1);
			m.putLongArray("pos", Arrays.copyOfRange(c.pos(), from, to));
			m.putIntArray("states", states);
			if (i == parts - 1) {
				ListTag biomes = new ListTag();
				c.biomes().forEach((chunk, sections) -> sections.forEach((y, section) -> {
					CompoundTag b = new CompoundTag();
					b.putLong("chunk", chunk);
					b.putInt("y", y);
					b.put("biomes", section);
					biomes.add(b);
				}));
				m.put("biomes", biomes);
			}
			toServer(m);
		}
	}

	/** Shown to the player only: the world keeps its blocks until Apply. */
	private void addPreview(Minecraft mc, Diff.Changes changes) {
		ClientLevel level = mc.level;
		BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
		for (int k = 0; k < changes.blocks(); k++) {
			long at = changes.pos()[k];
			BlockState to = changes.state()[k];
			p.set(at);
			BlockState held = under.containsKey(at) ? under.get(at) : level.getBlockState(p);
			if (held == to) {
				preview.remove(at);
				under.remove(at);
			} else {
				under.putIfAbsent(at, held);
				preview.put(at, to);
			}
			if (level.hasChunk(p.getX() >> 4, p.getZ() >> 4)) level.setBlock(p, to, WorldBridge.FLAGS);
		}
		changes.biomes().forEach((chunk, sections) -> previewBiomes.computeIfAbsent(chunk, c -> new HashMap<>()).putAll(sections));
		previewBoxes = boxes(WorldBridge.boxes(preview.keySet().stream().mapToLong(Long::longValue).toArray()));
		say(mc, Component.translatable("massif.status.preview", preview.size()));
	}

	/** The preview written into the world, as one change. */
	void applyPreview(Minecraft mc) {
		if (busy || request == null || (preview.isEmpty() && previewBiomes.isEmpty())) return;
		long[] pos = new long[preview.size()];
		BlockState[] state = new BlockState[pos.length];
		int k = 0;
		for (Map.Entry<Long, BlockState> e : preview.entrySet()) {
			pos[k] = e.getKey();
			state[k++] = e.getValue();
		}
		send(new Diff.Changes(pos, state, new HashMap<>(previewBiomes)), handled);
		preview.clear();
		under.clear();
		previewBiomes.clear();
		previewBoxes = List.of();
	}

	/** The world shown again as it is. */
	void discardPreview(Minecraft mc) {
		ClientLevel level = mc.level;
		BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
		if (level != null) {
			under.forEach((at, state) -> {
				p.set(at);
				if (level.hasChunk(p.getX() >> 4, p.getZ() >> 4)) level.setBlock(p, state, WorldBridge.FLAGS);
			});
		}
		preview.clear();
		under.clear();
		previewBiomes.clear();
		previewBoxes = List.of();
	}

	void mode(Minecraft mc, Mode to) {
		mode = to;
		// An Undo asked of Massif and not answered yet must not have the next send written in Preview.
		historyMove = false;
		if (to == Mode.LIVE) applyPreview(mc);
	}

	/** Massif is open on this request: it says where it looks. */
	boolean massifOpen() {
		return request != null && link.view() != null;
	}

	/**
	 * Takes back the player's last change. With Massif open, in Massif, whose map then comes into the world as any
	 * change, so that both keep the same history; with Massif closed, the server puts back what their last change in
	 * its log replaced.
	 */
	void undo(Minecraft mc) {
		if (massifOpen()) step(mc, 1);
		else fromLog("undo");
	}

	/** Makes the player's change undone again, in Massif while it is open, from the server's log once it is closed. */
	void redo(Minecraft mc) {
		if (massifOpen()) step(mc, -1);
		else fromLog("redo");
	}

	private static void fromLog(String op) {
		CompoundTag m = Net.op(op);
		m.putInt("id", -1);
		toServer(m);
	}

	/** Massif's history stepped back ({@code by} 1) or forward (-1). */
	private void step(Minecraft mc, int by) {
		try {
			link.history(request.seq(), back + by);
			back += by;
			historyMove = true;
			say(mc, Component.translatable(by > 0 ? "massif.status.undo_asked" : "massif.status.redo_asked"));
		} catch (IOException e) {
			fail(e);
		}
	}

	/**
	 * Massif's world height, when it changed: in singleplayer, its data pack put into the world, which takes it once
	 * rejoined; on a server, sent to it if the player is an admin, and taken once the server restarts.
	 */
	private void height(Minecraft mc, Link.Sent sent) {
		if (!dimension.equals(Level.OVERWORLD)) return;
		try {
			if (!packKnown) {
				pack = packOf(sent.base() != null ? sent.base() : sent.sent());
				packKnown = true;
			}
			String now = packOf(sent.sent());
			if (java.util.Objects.equals(now, pack)) return;
			pack = now;
			IntegratedServer server = mc.getSingleplayerServer();
			if (server == null) {
				// An admin's Massif gives the server its height, which it takes once restarted.
				if (standing == null || !standing.admin()) {
					status = Component.translatable("massif.status.height_server");
					return;
				}
				CompoundTag m = Net.op("height");
				if (now != null) {
					m.putString("pack", Files.readString(sent.sent().resolve("datapacks/massif_build_limits/pack.mcmeta")));
					m.putString("overworld", now);
				}
				toServer(m);
				return;
			}
			Path to = server.getWorldPath(LevelResource.ROOT).resolve("datapacks").resolve("massif_build_limits");
			if (now == null) Link.delete(to);
			else Link.copy(sent.sent().resolve("datapacks").resolve("massif_build_limits"), to);
			rejoin = true;
			status = Component.translatable("massif.status.height");
		} catch (IOException e) {
			fail(e);
		}
	}

	private static String packOf(Path export) throws IOException {
		Path f = export.resolve("datapacks/massif_build_limits/data/minecraft/dimension_type/overworld.json");
		return Files.isRegularFile(f) ? Files.readString(f) : null;
	}

	/** Leaves the world and opens it again, so that it takes Massif's height (singleplayer). */
	void rejoin(Minecraft mc) {
		rejoin = false;
		String save = Path.of(world).getFileName().toString();
		mc.disconnectWithSavingScreen();
		mc.createWorldOpenFlows().openWorld(save, () -> Compat.setScreen(mc, new TitleScreen()));
	}

	/** The boxes {@link WorldBridge#boxes} gives, as the game draws them. */
	static List<AABB> boxes(int[] b) {
		List<AABB> out = new ArrayList<>(b.length / 6);
		for (int i = 0; i + 5 < b.length; i += 6) out.add(new AABB(b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5]));
		return out;
	}

	/** The player's colour, as the server gave it. */
	static int color() {
		return standing != null ? standing.color() : 0x4FA3FF;
	}

	/** What changed, fading, in the colour of whoever changed it. */
	private static void highlight() {
		long now = System.currentTimeMillis();
		flashes.removeIf(f -> f.until() < now);
		for (Flash f : flashes) draw(f.boxes(), f.color(), (f.until() - now) / (float) FLASH);
	}

	private static void draw(List<AABB> boxes, int color, float a) {
		// Filled only when few: a large change outlined, not hidden behind a wall of colour.
		int stroke = (Math.round(a * 0xE0) << 24) | color;
		GizmoStyle style = boxes.size() > 64 ? GizmoStyle.stroke(stroke, 1) : GizmoStyle.strokeAndFill(stroke, 2, (Math.round(a * 0x50) << 24) | color);
		for (AABB b : boxes) Gizmos.cuboid(b, style);
	}

	/** Leaving a world: what the server said goes with it. */
	static void disconnected() {
		standing = null;
		AdminScreen.data = null;
		flashes.clear();
		seen.clear();
	}

	private void say(Minecraft mc, Component text) {
		status = text;
		if (mc.player != null && Compat.screen(mc) == null) mc.player.sendOverlayMessage(text);
	}

	private void fail(Throwable error) {
		Throwable cause = error.getCause() != null ? error.getCause() : error;
		LOG.error("Massif link", cause);
		status = Component.translatable("massif.status.failed", String.valueOf(cause.getMessage()));
	}
}
