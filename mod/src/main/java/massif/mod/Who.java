package massif.mod;

import java.util.UUID;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.ChunkPos;

/** Who works with Massif on this server: a player in the game, or a Massif joined through the server's own port ({@link Remote}). */
interface Who {
	/** Who they are for the journal: their player's id, or the id their Massif was given. */
	UUID id();

	/** Their link's key: the player's id for the game's, another for a Massif joined directly, so that one person may have both. */
	default UUID key() {
		return id();
	}

	String name();

	ServerLevel level();

	/** The chunk the land they ask for is around. */
	ChunkPos at();

	void send(CompoundTag m);

	static Who of(ServerPlayer p) {
		return new Played(p);
	}

	record Played(ServerPlayer player) implements Who {
		@Override
		public UUID id() {
			return player.getUUID();
		}

		@Override
		public String name() {
			return player.getPlainTextName();
		}

		@Override
		public ServerLevel level() {
			return player.level();
		}

		@Override
		public ChunkPos at() {
			return player.chunkPosition();
		}

		@Override
		public void send(CompoundTag m) {
			Net.send(player, m);
		}
	}
}
