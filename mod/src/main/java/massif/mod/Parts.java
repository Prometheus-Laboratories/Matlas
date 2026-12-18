package massif.mod;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.resources.Identifier;

import java.io.ByteArrayOutputStream;
import java.util.function.Consumer;

/**
 * A large message carried in pieces, for a loader that does not split them itself: the game takes at most 32 KiB
 * from a player and 1 MiB from the server. The pieces arrive in order; a whole message is at most {@link Net#MAX}.
 */
final class Parts {
	/** A piece's bytes, under each way's limit. */
	static final int UP = 30_000, DOWN = 1_000_000;

	record Up(boolean last, byte[] bytes) implements CustomPacketPayload {
		static final Type<Up> TYPE = new Type<>(Identifier.fromNamespaceAndPath("massif", "part_up"));
		static final StreamCodec<ByteBuf, Up> CODEC = StreamCodec.of((buf, p) -> write(buf, p.last, p.bytes), buf -> new Up(buf.readBoolean(), read(buf, UP)));

		@Override
		public Type<Up> type() {
			return TYPE;
		}
	}

	record Down(boolean last, byte[] bytes) implements CustomPacketPayload {
		static final Type<Down> TYPE = new Type<>(Identifier.fromNamespaceAndPath("massif", "part_down"));
		static final StreamCodec<ByteBuf, Down> CODEC = StreamCodec.of((buf, p) -> write(buf, p.last, p.bytes), buf -> new Down(buf.readBoolean(), read(buf, DOWN)));

		@Override
		public Type<Down> type() {
			return TYPE;
		}
	}

	interface Piece {
		void send(boolean last, byte[] bytes);
	}

	/** The pieces of one sender, put back together; null until the last one. */
	static final class Joiner {
		private ByteArrayOutputStream held = new ByteArrayOutputStream();
		private boolean tooMuch;

		<T> void add(boolean last, byte[] bytes, StreamCodec<ByteBuf, T> codec, Consumer<T> whole) {
			// A sender past the limit has its message dropped, not kept in memory.
			tooMuch |= held.size() + bytes.length > Net.MAX;
			if (!tooMuch) held.writeBytes(bytes);
			if (!last) return;
			boolean drop = tooMuch;
			byte[] all = held.toByteArray();
			held = new ByteArrayOutputStream();
			tooMuch = false;
			if (!drop) whole.accept(codec.decode(Unpooled.wrappedBuffer(all)));
		}
	}

	private Parts() {}

	static <T> void split(StreamCodec<ByteBuf, T> codec, T message, int size, Piece piece) {
		ByteBuf buf = Unpooled.buffer();
		codec.encode(buf, message);
		while (buf.isReadable()) {
			byte[] bytes = new byte[Math.min(size, buf.readableBytes())];
			buf.readBytes(bytes);
			piece.send(!buf.isReadable(), bytes);
		}
		buf.release();
	}

	private static void write(ByteBuf buf, boolean last, byte[] bytes) {
		buf.writeBoolean(last);
		new FriendlyByteBuf(buf).writeByteArray(bytes);
	}

	private static byte[] read(ByteBuf buf, int max) {
		return new FriendlyByteBuf(buf).readByteArray(max);
	}
}
