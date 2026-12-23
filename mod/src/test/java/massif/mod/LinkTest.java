package massif.mod;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonParser;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.stream.LongStream;
import net.minecraft.core.BlockPos;
import net.minecraft.world.phys.AABB;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class LinkTest {
	@Test
	void a_file_massif_is_reading_is_replaced_once_read(@TempDir Path dir) throws Exception {
		Path file = dir.resolve("peers.json");
		Link.writeWhole(file, "old");
		var in = Files.newInputStream(file);
		Thread reader = Thread.ofPlatform().start(() -> {
			try (in) {
				Thread.sleep(20);
			} catch (Exception e) {
				throw new RuntimeException(e);
			}
		});
		Link.writeWhole(file, "new");
		reader.join();
		assertEquals("new", Files.readString(file));
	}

	@Test
	void a_request_replaces_the_last_one_and_a_send_is_read(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		Files.createDirectories(dir.resolve("base-1/region"));
		Files.createDirectories(dir.resolve("sent-1-2"));
		Files.createDirectories(dir.resolve("world-1/region"));
		Files.createDirectories(dir.resolve("world-7/region"));
		Files.writeString(dir.resolve("sent.json"), "{}");
		link.write(new Link.Request(7, "C:/saves/New World", "overworld", new int[] {-16, -16, 16, 16}, "26.3"));
		// The folders of the request before are gone, and so is what Massif told of it; the land of this one stays.
		assertFalse(Files.exists(dir.resolve("base-1")));
		assertFalse(Files.exists(dir.resolve("sent-1-2")));
		assertFalse(Files.exists(dir.resolve("world-1")));
		assertTrue(Files.exists(dir.resolve("world-7/region")));
		assertNull(link.sent());
		var request = JsonParser.parseString(Files.readString(link.requestFile())).getAsJsonObject();
		assertEquals(7, request.get("seq").getAsLong());
		assertEquals("[-16,-16,16,16]", request.get("area").toString());
		// As Massif writes it (game_link.rs).
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\": 3, \"base\": \"C:\\\\link\\\\base-7\", \"sent\": \"C:\\\\link\\\\sent-7-3\"}");
		Link.Sent sent = link.sent();
		assertEquals(3, sent.n());
		assertEquals(Path.of("C:\\link\\sent-7-3"), sent.sent());
		assertNull(sent.chunks());
		// A send of what changed, nothing met for the first time; one passed over, read from its own folder.
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\": 5, \"base\": null, \"sent\": \"C:\\\\link\\\\sent-7-5\", \"chunks\": [[-1, -1, 8, 8]]}");
		assertNull(link.sent().base());
		assertEquals("[-1, -1, 8, 8]", java.util.Arrays.toString(link.sent().chunks()[0]));
		Files.createDirectories(dir.resolve("sent-7-4"));
		Files.writeString(dir.resolve("sent-7-4/send.json"), "{\"seq\": 7, \"n\": 4, \"base\": \"C:\\\\link\\\\base-7-4\", \"sent\": \"C:\\\\link\\\\sent-7-4\", \"chunks\": null}");
		assertEquals(Path.of("C:\\link\\base-7-4"), link.sent(7, 4).base());
		assertNull(link.sent(7, 3));
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\"");
		assertNull(link.sent());
	}

	@Test
	void where_massif_looks_is_read_until_it_goes_quiet(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		assertNull(link.view());
		// As Massif writes it (game_link.rs): a 3D view's camera has no area.
		Path file = dir.resolve("view.json");
		Files.writeString(file, "{\"eye\":[-800.5,300.0,-400.5],\"target\":[-790.5,70.0,-380.5],\"area\":[-1000.0,-600.0,-600.0,-200.0]}");
		Link.View view = link.view();
		assertEquals(300.0, view.eye()[1]);
		assertEquals(-200.0, view.area()[3]);
		Files.writeString(file, "{\"eye\":[1.0,2.0,3.0],\"target\":[4.0,5.0,6.0],\"area\":null}");
		Files.setLastModifiedTime(file, java.nio.file.attribute.FileTime.fromMillis(System.currentTimeMillis() + 1000));
		assertNull(link.view().area());
		// Not said again for a while: Massif is gone.
		Files.setLastModifiedTime(file, java.nio.file.attribute.FileTime.fromMillis(System.currentTimeMillis() - Link.VIEW_ALIVE - 1000));
		assertNull(link.view());
	}

	@Test
	void a_view_goes_to_the_other_players_in_sixteenths_of_a_block() {
		Link.View v = Bridge.Seen.unpack(Bridge.Seen.pack(new Link.View(new double[] {-800.5, 300, -400.5}, new double[] {1.03, 64, 2}, new double[] {-1000, -600, -600, -200})));
		assertEquals(-800.5, v.eye()[0]);
		assertEquals(1.0, v.target()[0]);
		assertEquals(-200.0, v.area()[3]);
		assertNull(Bridge.Seen.unpack(Bridge.Seen.pack(new Link.View(new double[] {0, 0, 0}, new double[] {0, 0, 0}, null))).area());
		Link.View three = Bridge.Seen.unpack(Bridge.Seen.pack(new Link.View(new double[] {0, 0, 0}, new double[] {1, 2, 3}, null, 0, null, new double[] {4, 5, 6})));
		assertEquals(6.0, three.center()[2]);
		assertNull(three.area());
		// Massif closed, or something else sent: no eye.
		assertNull(Bridge.Seen.unpack(Bridge.Seen.pack(null)));
		assertNull(Bridge.Seen.unpack(new int[7]));
	}

	@Test
	void changes_are_boxed_by_column_then_by_chunk() {
		List<AABB> one = Bridge.boxes(WorldBridge.boxes(new long[] {BlockPos.asLong(5, 70, -3), BlockPos.asLong(5, 64, -3), BlockPos.asLong(5, 66, -3)}));
		assertEquals(List.of(new AABB(5, 64, -3, 6, 71, -2)), one);
		// More columns than are drawn one by one: a box a chunk.
		long[] many = LongStream.range(0, 80 * 80).map(i -> BlockPos.asLong((int) (i % 80), 60 + (int) (i % 3), (int) (i / 80) - 40)).toArray();
		List<AABB> chunks = Bridge.boxes(WorldBridge.boxes(many));
		assertEquals(6 * 5, chunks.size());
		assertTrue(chunks.contains(new AABB(0, 60, -48, 16, 63, -32)));
		assertEquals(64, chunks.stream().mapToDouble(b -> b.minX).max().orElseThrow());
		assertEquals(32, chunks.stream().mapToDouble(b -> b.minZ).max().orElseThrow());
	}
}
