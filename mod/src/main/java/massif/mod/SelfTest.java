package massif.mod;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ClientInformation;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.players.NameAndId;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.levelgen.Heightmap;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.function.BooleanSupplier;

/**
 * {@code -Dmassif.selftest}: the game asks a server for its land ({@link #client}); and a server tries the mod's server side by itself, on any version and loader, then stops.
 * A player nobody plays sends what a game sends (refused, then as an operator the land, a change written, undone and
 * redone, Sync, a player denied) and what the server answers is checked. The log says PASSED, or what failed and
 * the server ends with status 1.
 */
final class SelfTest {
	static final boolean ON = System.getProperty("massif.selftest") != null;
	/** A step that is not done by then has failed: a minute. */
	private static final int PATIENCE = 1200;

	private record Step(String name, Runnable act, BooleanSupplier done) {}

	private static final List<Step> steps = new ArrayList<>();
	/** What the server sent the player since the step began. */
	private static final List<CompoundTag> heard = new ArrayList<>();
	private static int at, waited;

	private static boolean asked;

	private SelfTest() {}

	/**
	 * In the game, in the world the server's self-test left: the land is asked for and must come back, over the
	 * loader's own network. The message asked with is made large, so that both ways carry one too big for a packet.
	 */
	static void client(Minecraft mc) {
		if (!mc.isGameLoadFinished()) return;
		if (++waited > PATIENCE * 2) {
			MassifServer.LOG.error("Massif selftest: CLIENT FAILED, {}", asked ? "no land came" : "no world with the mod was joined");
			Runtime.getRuntime().halt(1);
		}
		if (mc.player == null || asked || !Net.served.getAsBoolean()) return;
		CompoundTag m = Net.op("area");
		m.putByteArray("padding", new byte[100_000]);
		Net.toServer.accept(new Net.ToServer(m));
		asked = true;
	}

	static void heard(Minecraft mc, CompoundTag m) {
		if (!asked || !m.getStringOr("op", "").equals("chunks") || m.getListOrEmpty("chunks").isEmpty()) return;
		MassifServer.LOG.info("Massif selftest: CLIENT PASSED, {} chunks came", m.getListOrEmpty("chunks").size());
		asked = false;
		waited = Integer.MIN_VALUE;
		mc.stop();
	}

	static void tick(MinecraftServer server) {
		if (at < 0) return;
		try {
			if (steps.isEmpty()) plan(server);
			Step step = steps.get(at);
			if (waited++ == 0) {
				heard.clear();
				step.act.run();
			} else if (step.done.getAsBoolean()) {
				MassifServer.LOG.info("Massif selftest: {}", step.name);
				waited = 0;
				if (++at == steps.size()) {
					at = -1;
					MassifServer.LOG.info("Massif selftest: PASSED");
					server.halt(false);
				}
			} else if (waited > PATIENCE) {
				throw new AssertionError("never done; heard " + heard.stream().map(SelfTest::brief).toList());
			}
		} catch (Throwable e) {
			MassifServer.LOG.error("Massif selftest: FAILED at {}", at < steps.size() && at >= 0 ? steps.get(at).name : "the start", e);
			Runtime.getRuntime().halt(1);
		}
	}

	private static void plan(MinecraftServer server) {
		ServerLevel level = server.overworld();
		ServerPlayer p = new ServerPlayer(server, level, new GameProfile(new UUID(1, 2), "SelfTest"), ClientInformation.createDefault());
		NameAndId who = new NameAndId(p.getUUID(), "SelfTest");
		level.getChunk(0, 0);
		int y = level.getHeight(Heightmap.Types.WORLD_SURFACE, 8, 8);
		BlockPos foot = new BlockPos(8, y, 8), beside = foot.east(3);
		p.setPos(foot.getX(), foot.getY(), foot.getZ());
		Net.modded = q -> q == p;
		Net.toClient = (q, m) -> heard.add(m.body());
		MassifServer.online = s -> List.of(p);
		long[] seq = {0};

		steps.add(new Step("a player who is no operator is refused",
			() -> send(p, "area", m -> {}),
			() -> said("massif.status.denied")));
		steps.add(new Step("an operator gets the land",
			() -> {
				server.getPlayerList().op(who);
				send(p, "area", m -> {});
			},
			() -> {
				for (CompoundTag m : List.copyOf(heard)) {
					if (!m.getStringOr("op", "").equals("chunks")) continue;
					heard.remove(m);
					seq[0] = m.getLongOr("seq", 0);
					if (m.getListOrEmpty("chunks").isEmpty() && m.getIntOr("sent", 0) == 0) throw new AssertionError("no land sent");
					if (m.getIntOr("sent", 0) >= m.getIntOr("total", 1)) return true;
					send(p, "more", more -> more.putLong("seq", seq[0]));
				}
				return false;
			}));
		steps.add(new Step("a change of Massif's is written and logged",
			() -> send(p, "write", m -> {
				write(m, seq[0], 1, foot, 5, Blocks.GOLD_BLOCK);
				PalettedContainerFactory factory = PalettedContainerFactory.create(server.registryAccess());
				var desert = server.registryAccess().lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.DESERT);
				//? if >=26.4 {
				/*var section = factory.createForNoiseBiomes();
				*///?} else {
				var section = factory.createForBiomes();
				//?}
				for (int i = 0; i < 64; i++) section.getAndSetUnchecked(i & 3, i >> 4, i >> 2 & 3, desert);
				CompoundTag b = new CompoundTag();
				b.putLong("chunk", ChunkPos.pack(foot));
				b.putInt("y", SectionPos.blockToSectionCoord(foot.getY()));
				//? if >=26.4 {
				/*b.put("biomes", factory.noiseBiomeContainerCodec().encodeStart(NbtOps.INSTANCE, section).getOrThrow());
				*///?} else {
				b.put("biomes", factory.biomeContainerCodec().encodeStart(NbtOps.INSTANCE, section).getOrThrow());
				//?}
				ListTag biomes = new ListTag();
				biomes.add(b);
				m.put("biomes", biomes);
			}),
			() -> {
				if (MassifServer.journal.log.isEmpty()) return false;
				Journal.Entry e = MassifServer.journal.log.getLast();
				if (e.blocks != 5 || e.chunks != 1) throw new AssertionError("logged " + e.blocks + " blocks, " + e.chunks + " chunks of biomes");
				check(level.getBlockState(foot.above(4)).is(Blocks.GOLD_BLOCK), "no gold");
				check(level.getBiome(foot).is(Biomes.DESERT), "no desert");
				return true;
			}));
		steps.add(new Step("undone",
			() -> send(p, "undo", m -> {}),
			() -> level.getBlockState(foot).isAir() && level.getBlockState(foot.above(4)).isAir() && !level.getBiome(foot).is(Biomes.DESERT)));
		steps.add(new Step("redone",
			() -> send(p, "redo", m -> {}),
			() -> level.getBlockState(foot.above(4)).is(Blocks.GOLD_BLOCK) && level.getBiome(foot).is(Biomes.DESERT)));
		steps.add(new Step("Sync sends back what changes in the world",
			() -> {
				send(p, "sync", m -> m.putBoolean("on", true));
				level.setBlock(beside, Blocks.STONE.defaultBlockState(), Block.UPDATE_ALL);
			},
			() -> heard.stream().anyMatch(m -> m.getStringOr("op", "").equals("synced") && !m.getListOrEmpty("chunks").isEmpty())));
		steps.add(new Step("a player denied changes nothing",
			() -> {
				send(p, "permit", m -> {
					m.putString("player", p.getUUID().toString());
					m.putInt("allowed", 0);
				});
				server.getPlayerList().deop(who);
				send(p, "write", m -> write(m, seq[0], 2, beside.above(), 1, Blocks.LAPIS_BLOCK));
			},
			() -> {
				if (!said("massif.status.denied")) return false;
				check(level.getBlockState(beside.above()).isAir(), "a player denied changed the world");
				check(MassifServer.journal.log.size() == 1, "a player denied changed the log");
				return true;
			}));
	}

	private static void send(ServerPlayer p, String op, java.util.function.Consumer<CompoundTag> with) {
		CompoundTag m = Net.op(op);
		with.accept(m);
		MassifServer.receive(p, m);
	}

	/** A whole change: a column of {@code n} blocks. */
	private static void write(CompoundTag m, long seq, long send, BlockPos foot, int n, Block block) {
		long[] pos = new long[n];
		int[] states = new int[n];
		for (int i = 0; i < n; i++) {
			pos[i] = foot.above(i).asLong();
			states[i] = Block.getId(block.defaultBlockState());
		}
		m.putLong("seq", seq);
		m.putLong("n", send);
		m.putBoolean("first", true);
		m.putBoolean("more", false);
		m.putLongArray("pos", pos);
		m.putIntArray("states", states);
	}

	private static boolean said(String key) {
		return heard.stream().anyMatch(m -> m.get("said") != null && ComponentSerialization.CODEC.parse(NbtOps.INSTANCE, m.get("said")).result()
			.map(c -> c.getContents() instanceof TranslatableContents t && t.getKey().equals(key)).orElse(false));
	}

	private static String brief(CompoundTag m) {
		return m.getStringOr("op", "?") + (m.get("said") != null ? " " + m.get("said") : "");
	}

	private static void check(boolean ok, String otherwise) {
		if (!ok) throw new AssertionError(otherwise);
	}
}
