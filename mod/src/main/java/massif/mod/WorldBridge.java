package massif.mod;

import net.minecraft.world.level.Level;
import net.minecraft.resources.ResourceKey;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.SharedConstants;
import java.nio.file.Path;
import java.io.IOException;
import java.util.Optional;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.QuartPos;
import net.minecraft.core.Registry;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.server.level.ChunkMap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.ai.village.poi.PoiTypes;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerRO;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.lighting.ChunkSkyLightSources;
import net.minecraft.world.level.lighting.LevelLightEngine;
import net.minecraft.world.level.lighting.LightEngine;

/** Massif's changes written into the world, and put back. Every method runs on the server thread. */
public final class WorldBridge {
	/**
	 * Blocks written as terrain, without the side effects of a player placing them: no water flowing into
	 * ground lowered beside it, no sand falling, no shape updates of the neighbours, no container spilling its
	 * items. The world takes the blocks exactly as Massif has them.
	 */
	static final int FLAGS = Block.UPDATE_CLIENTS | Block.UPDATE_SKIP_ALL_SIDEEFFECTS;
	private static final int COLUMNS = 4096;

	private WorldBridge() {}

	/** What a write replaced and what it wrote, to undo and redo it: blocks, and the biomes of the sections it changed. */
	public record Written(long[] pos, BlockState[] was, BlockState[] now, Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomesWere, Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomesNow) {
		public int blocks() {
			return pos.length;
		}

		/** A change written in parts, as one: the parts hold different blocks, and the biomes come with the last. */
		static Written concat(List<Written> parts) {
			if (parts.size() == 1) return parts.getFirst();
			long[] pos = parts.stream().flatMapToLong(w -> Arrays.stream(w.pos)).toArray();
			BlockState[] was = parts.stream().flatMap(w -> Arrays.stream(w.was)).toArray(BlockState[]::new), now = parts.stream().flatMap(w -> Arrays.stream(w.now)).toArray(BlockState[]::new);
			Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomesWere = new HashMap<>(), biomesNow = new HashMap<>();
			for (Written w : parts) {
				biomesWere.putAll(w.biomesWere);
				biomesNow.putAll(w.biomesNow);
			}
			return new Written(pos, was, now, biomesWere, biomesNow);
		}
	}

	// shortcut: a block with a block entity (a chest, a sign) is written empty, as Massif's export data for it is not read; read the chunk's block_entities when Massif places them.
	public static Written write(ServerLevel level, long[] pos, BlockState[] state, Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomes) {
		List<Long> at = new ArrayList<>();
		List<BlockState> was = new ArrayList<>(), now = new ArrayList<>();
		Direct d = new Direct(level);
		// Should a block fail, those written before it are still saved and sent.
		try {
			for (int k = 0; k < pos.length; k++) {
				if (level.isOutsideBuildHeight(BlockPos.getY(pos[k]))) continue;
				BlockState old = d.set(pos[k], state[k]);
				if (old == state[k]) continue;
				at.add(pos[k]);
				was.add(old);
				now.add(state[k]);
			}
		} finally {
			d.done();
		}
		Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomesWere = biomes(level, biomes), biomesNow = new HashMap<>();
		biomesWere.forEach((chunk, sections) -> sections.keySet().forEach(y -> biomesNow.computeIfAbsent(chunk, c -> new HashMap<>()).put(y, biomes.get(chunk).get(y))));
		return new Written(at.stream().mapToLong(Long::longValue).toArray(), was.toArray(BlockState[]::new), now.toArray(BlockState[]::new), biomesWere, biomesNow);
	}

	/**
	 * Writes {@code to} where the world still holds {@code from}, the last block first, and gives the sections their
	 * {@code biomes}: a change undone ({@code from} what it wrote, {@code to} what it replaced) or redone, without
	 * touching what was changed since. Returns the blocks written.
	 */
	public static int swap(ServerLevel level, long[] pos, BlockState[] from, BlockState[] to, Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomes) {
		int n = 0;
		Direct d = new Direct(level);
		try {
			for (int k = pos.length - 1; k >= 0; k--) {
				if (level.isOutsideBuildHeight(BlockPos.getY(pos[k])) || d.get(pos[k]) != from[k]) continue;
				d.set(pos[k], to[k]);
				n++;
			}
		} finally {
			d.done();
		}
		biomes(level, biomes);
		return n;
	}

	/**
	 * Boxes around what changed, {@code x0, y0, z0, x1, y1, z1} each: a column each, or a square of 16, 128 or 1,024
	 * blocks each, the smallest that gives no more than {@link #COLUMNS} boxes, so that a large change stays quick to
	 * send and to draw.
	 */
	static int[] boxes(long[] pos) {
		Map<Long, int[]> columns = new HashMap<>();
		for (long p : pos) span(columns, ChunkPos.pack(BlockPos.getX(p), BlockPos.getZ(p)), BlockPos.getY(p));
		int shift = 0;
		for (int by : new int[] {4, 7, 10}) {
			if (columns.size() <= COLUMNS) break;
			Map<Long, int[]> coarser = new HashMap<>();
			int step = by - shift;
			columns.forEach((cell, ys) -> {
				long key = ChunkPos.pack(ChunkPos.getX(cell) >> step, ChunkPos.getZ(cell) >> step);
				span(coarser, key, ys[0]);
				span(coarser, key, ys[1]);
			});
			columns = coarser;
			shift = by;
		}
		int[] out = new int[columns.size() * 6];
		int size = 1 << shift, i = 0;
		for (Map.Entry<Long, int[]> e : columns.entrySet()) {
			long c = e.getKey();
			int x = ChunkPos.getX(c) << shift, z = ChunkPos.getZ(c) << shift;
			int[] ys = e.getValue();
			System.arraycopy(new int[] {x, ys[0], z, x + size, ys[1] + 1, z + size}, 0, out, i, 6);
			i += 6;
		}
		return out;
	}

	private static void span(Map<Long, int[]> m, long key, int y) {
		int[] ys = m.computeIfAbsent(key, k -> new int[] {y, y});
		ys[0] = Math.min(ys[0], y);
		ys[1] = Math.max(ys[1], y);
	}

	/**
	 * Blocks written straight into their chunks' sections, as FastAsyncWorldEdit does, rather than one by one through the
	 * level: only what keeps the world whole is done for each (its heightmaps, a section turning empty or not, the light
	 * where it changes), and the players get a chunk changed in many places whole, once, rather than block by block.
	 * Blocks that hold data or are a point of interest (a chest, a bed, a portal) go through the level, which keeps those.
	 */
	static final class Direct {
		/** Changed blocks past which a chunk is sent again whole. */
		private static final int RESEND = 256;
		private final ServerLevel level;
		private final LevelLightEngine light;
		private final BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
		private final Map<Long, List<Long>> changed = new HashMap<>();
		private LevelChunk chunk;
		private long at = Long.MIN_VALUE;

		Direct(ServerLevel level) {
			this.level = level;
			this.light = level.getChunkSource().getLightEngine();
		}

		private LevelChunkSection section(long pos) {
			p.set(pos);
			long c = ChunkPos.pack(p.getX() >> 4, p.getZ() >> 4);
			if (c != at) {
				chunk = level.getChunk(p.getX() >> 4, p.getZ() >> 4);
				at = c;
			}
			return chunk.getSection(chunk.getSectionIndex(p.getY()));
		}

		BlockState get(long pos) {
			return section(pos).getBlockState(p.getX() & 15, p.getY() & 15, p.getZ() & 15);
		}

		/** Writes a block within the world's height; returns what it replaced. */
		BlockState set(long pos, BlockState to) {
			LevelChunkSection s = section(pos);
			int x = p.getX() & 15, y = p.getY(), z = p.getZ() & 15;
			BlockState old = s.getBlockState(x, y & 15, z);
			if (old == to) return old;
			if (old.hasBlockEntity() || to.hasBlockEntity() || PoiTypes.hasPoi(old) || PoiTypes.hasPoi(to)) {
				level.setBlock(p, to, FLAGS);
				return old;
			}
			boolean empty = s.hasOnlyAir();
			// The server's thread only: no lock.
			s.setBlockState(x, y & 15, z, to, false);
			for (Map.Entry<Heightmap.Types, Heightmap> h : chunk.getHeightmaps()) h.getValue().update(x, y, z, to);
			if (empty != s.hasOnlyAir()) {
				light.updateSectionStatus(p, s.hasOnlyAir());
				level.getChunkSource().onSectionEmptinessChanged(p.getX() >> 4, SectionPos.blockToSectionCoord(y), p.getZ() >> 4, s.hasOnlyAir());
			}
			changed.computeIfAbsent(at, c -> new ArrayList<>()).add(pos);
			if (LightEngine.hasDifferentLightProperties(old, to)) {
				// Null under a mod's light engine (ScalableLux, Starlight), which keeps its own sources and takes checkBlock.
				ChunkSkyLightSources sky = chunk.getSkyLightSources();
				if (sky != null) sky.update(chunk, x, y, z);
				light.checkBlock(p);
			}
			return old;
		}

		/** The chunks changed saved, and shown to the players who see them. */
		void done() {
			ChunkMap map = level.getChunkSource().chunkMap;
			changed.forEach((c, blocks) -> {
				LevelChunk ch = level.getChunk(ChunkPos.getX(c), ChunkPos.getZ(c));
				ch.markUnsaved();
				// Written past LevelChunk.setBlockState: the Massifs kept in sync told here.
				MassifServer.touched(level, c);
				if (blocks.size() <= RESEND) {
					for (long b : blocks) level.getChunkSource().blockChanged(p.set(b));
					return;
				}
				List<ServerPlayer> players = map.getPlayers(ch.getPos(), false);
				// Its light follows as the light engine works it out, as for any change.
				if (!players.isEmpty()) {
					ClientboundLevelChunkWithLightPacket packet = new ClientboundLevelChunkWithLightPacket(ch, light, null, null);
					for (ServerPlayer q : players) q.connection.send(packet);
				}
			});
			changed.clear();
		}
	}

	/** Gives whole sections their biomes, and sends the chunks' biomes to the players; returns those replaced. */
	static Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomes(ServerLevel level, Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomes) {
		Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> was = new HashMap<>();
		List<ChunkAccess> changed = new ArrayList<>();
		// Biomes kept from before the world was left and rejoined (an undo, a preview) are the old server's: sent as they are, the client reads id -1 and disconnects.
		Registry<Biome> registry = level.registryAccess().lookupOrThrow(Registries.BIOME);
		biomes.forEach((key, sections) -> {
			LevelChunk chunk = level.getChunk(ChunkPos.getX(key), ChunkPos.getZ(key));
			Map<Integer, PalettedContainerRO<Holder<Biome>>> old = new HashMap<>();
			sections.keySet().forEach(y -> {
				int i = chunk.getSectionIndexFromSectionY(y);
				if (i >= 0 && i < chunk.getSections().length) old.put(y, chunk.getSection(i).getBiomes());
			});
			if (old.isEmpty()) return;
			// Each section's biomes are made anew, so the containers kept in `old` stay as they were.
			//? if >=26.4 {
			/*chunk.fillBiomes((x, y, z) -> biomeAt(registry, sections, chunk, x, y, z));
			*///?} elif >=26.3 {
			chunk.fillBiomesFromNoise((x, y, z) -> biomeAt(registry, sections, chunk, x, y, z));
			//?} else {
			/*chunk.fillBiomesFromNoise((x, y, z, sampler) -> biomeAt(registry, sections, chunk, x, y, z), level.getChunkSource().randomState().sampler());
			*///?}
			chunk.markUnsaved();
			was.put(key, old);
			changed.add(chunk);
		});
		if (!changed.isEmpty()) level.getChunkSource().chunkMap.resendBiomesForChunks(changed);
		return was;
	}

	/** The biome to put at a cell (in quarter blocks) of a chunk: the one given for its section, else the one there. */
	private static Holder<Biome> biomeAt(Registry<Biome> registry, Map<Integer, PalettedContainerRO<Holder<Biome>>> sections, LevelChunk chunk, int x, int y, int z) {
		//? if >=26.4 {
		/*// Asked block by block.
		PalettedContainerRO<Holder<Biome>> to = sections.get(SectionPos.blockToSectionCoord(y));
		return to != null ? registry.getOrThrow(to.get(x & 15, y & 15, z & 15).unwrapKey().orElseThrow()) : chunk.getBiome(x, y, z);
		*///?} else {
		// Asked by cells of 4 blocks.
		PalettedContainerRO<Holder<Biome>> to = sections.get(QuartPos.toSection(y));
		return to != null ? registry.getOrThrow(to.get(x & 3, y & 3, z & 3).unwrapKey().orElseThrow()) : chunk.getNoiseBiome(x, y, z);
		//?}
	}

	/** A section's biomes as Massif sends them, one per cell of 4 blocks, as the game holds them. */
	static Optional<PalettedContainerRO<Holder<Biome>>> biomesSent(PalettedContainerFactory factory, Tag tag) {
		//? if >=26.4 {
		/*return factory.noiseBiomeContainerCodec().parse(NbtOps.INSTANCE, tag).result().map(cells -> {
			var blocks = factory.createForBiomes();
			for (int y = 0; y < 16; y++) for (int z = 0; z < 16; z++) for (int x = 0; x < 16; x++) blocks.getAndSetUnchecked(x, y, z, cells.get(x >> 2, y >> 2, z >> 2));
			return blocks;
		});
		*///?} else {
		return factory.biomeContainerCodec().parse(NbtOps.INSTANCE, tag).result().map(section -> section);
		//?}
	}

	/** A section's biomes; for tests. */
	static PalettedContainerRO<Holder<Biome>> biomesOf(ServerLevel level, BlockPos pos) {
		LevelChunk chunk = level.getChunkAt(pos);
		LevelChunkSection s = chunk.getSection(chunk.getSectionIndex(pos.getY()));
		return s.getBiomes();
	}

	/** What Massif's import reads of a world's level.dat: its name, version, and the dimension's height as the game has it. */
	static void levelDat(Path world, String name, ResourceKey<Level> dimension, int minY, int height) throws IOException {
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
}
