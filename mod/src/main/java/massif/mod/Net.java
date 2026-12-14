package massif.mod;

import java.util.function.Predicate;
import java.util.function.Consumer;
import java.util.function.BooleanSupplier;
import java.util.function.BiConsumer;
import io.netty.buffer.ByteBuf;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.resources.Identifier;
import net.minecraft.server.level.ServerPlayer;

/**
 * What the game and the server say to each other about Massif, in singleplayer as on a dedicated server: a
 * message each way, its {@code op} naming what it is (see {@link MassifServer} for the server's, {@code Bridge}
 * for the game's). The loader's entry points register them, set how they travel, and split the large ones, land sent to Massif or a change coming back.
 */
final class Net {
	/** The most a message weighs: a player's change is sent in parts below it ({@code Bridge.PART} blocks each). */
	static final int MAX = 16 << 20;

	record ToServer(CompoundTag body) implements CustomPacketPayload {
		static final Type<ToServer> TYPE = new Type<>(Identifier.fromNamespaceAndPath("massif", "to_server"));
		// From a player: read within a quota, as the server cannot trust it.
		static final StreamCodec<ByteBuf, ToServer> CODEC = StreamCodec.of((buf, m) -> FriendlyByteBuf.writeNbt(buf, m.body), buf -> new ToServer(FriendlyByteBuf.readNbt(buf, NbtAccounter.create(MAX)) instanceof CompoundTag c ? c : new CompoundTag()));

		@Override
		public Type<ToServer> type() {
			return TYPE;
		}
	}

	record ToClient(CompoundTag body) implements CustomPacketPayload {
		static final Type<ToClient> TYPE = new Type<>(Identifier.fromNamespaceAndPath("massif", "to_client"));
		static final StreamCodec<ByteBuf, ToClient> CODEC = ByteBufCodecs.TRUSTED_COMPOUND_TAG.map(ToClient::new, ToClient::body);

		@Override
		public Type<ToClient> type() {
			return TYPE;
		}
	}

	// The loader's, set by its entry points; the last two by the client's.
	static Predicate<ServerPlayer> modded;
	static BiConsumer<ServerPlayer, ToClient> toClient;
	static BooleanSupplier served;
	static Consumer<ToServer> toServer;

	private Net() {}

	static CompoundTag op(String op) {
		CompoundTag m = new CompoundTag();
		m.putString("op", op);
		return m;
	}

	/** To a player whose game has Massif's mod; nothing to one without it. */
	static void send(ServerPlayer player, CompoundTag m) {
		if (modded.test(player)) toClient.accept(player, new ToClient(m));
	}
}
