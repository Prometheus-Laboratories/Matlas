package massif.mod;

import io.netty.buffer.ByteBuf;
import net.minecraft.network.codec.ByteBufCodecs;
import org.junit.jupiter.api.Test;

import java.util.ArrayList;
import java.util.List;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

class PartsTest {
	@Test
	void splitAndJoined() {
		byte[] message = new byte[100_000];
		for (int i = 0; i < message.length; i++) message[i] = (byte) i;
		List<byte[]> whole = new ArrayList<>();
		Parts.Joiner joiner = new Parts.Joiner();
		int[] pieces = {0};
		net.minecraft.network.codec.StreamCodec<ByteBuf, byte[]> codec = ByteBufCodecs.BYTE_ARRAY;
		for (int round = 0; round < 2; round++) {
			Parts.split(codec, message, Parts.UP, (last, bytes) -> {
				pieces[0]++;
				assertTrue(bytes.length <= Parts.UP);
				joiner.add(last, bytes, codec, whole::add);
			});
		}
		assertEquals(8, pieces[0]);
		assertEquals(2, whole.size());
		assertArrayEquals(message, whole.get(1));
	}

	@Test
	void tooMuchIsDropped() {
		Parts.Joiner joiner = new Parts.Joiner();
		List<byte[]> whole = new ArrayList<>();
		for (int i = 0; i < 20; i++) joiner.add(i == 19, new byte[Parts.DOWN], ByteBufCodecs.BYTE_ARRAY, whole::add);
		assertTrue(whole.isEmpty());
	}
}
