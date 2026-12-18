package massif.mod;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class JournalTest {
	private static final UUID ALEX = UUID.fromString("00000000-0000-0000-0000-00000000000a"), STEVE = UUID.fromString("00000000-0000-0000-0000-00000000000b");

	private static Journal.Entry change(Journal j, UUID player) {
		Journal.Entry e = new Journal.Entry();
		e.id = j.next++;
		e.player = player;
		e.name = player == ALEX ? "Alex" : "Steve";
		e.dimension = "minecraft:overworld";
		e.time = 1_700_000_000_000L + e.id;
		j.log.add(e);
		return e;
	}

	@Test
	void a_players_undo_and_redo_follow_their_own_changes(@TempDir Path dir) {
		Journal j = Journal.load(dir);
		for (int i = 1; i <= 5; i++) change(j, i % 2 == 1 ? ALEX : STEVE);
		assertEquals(5, j.last(ALEX, false).id);
		assertNull(j.last(ALEX, true));
		// Alex undoes 5 then 3: 3 is redone first, then 5.
		j.entry(5).undone = true;
		j.entry(3).undone = true;
		assertEquals(1, j.last(ALEX, false).id);
		assertEquals(3, j.last(ALEX, true).id);
		assertArrayEquals(new int[] {1, 2}, j.undos(ALEX));
		assertArrayEquals(new int[] {2, 0}, j.undos(STEVE));
		// A new change: what was undone before it is no longer redone.
		change(j, ALEX);
		assertNull(j.last(ALEX, true));
		assertArrayEquals(new int[] {2, 0}, j.undos(ALEX));
		// An admin undid one of Steve's changes in the middle: Steve's own Undo still takes his last.
		j.entry(2).undone = true;
		assertEquals(4, j.last(STEVE, false).id);
		assertNull(j.last(STEVE, true));
	}

	@Test
	void what_the_admins_decide_and_the_log_are_saved_and_read_back(@TempDir Path dir) {
		Journal j = Journal.load(dir);
		Set<Integer> colors = new HashSet<>();
		for (int i = 0; i < 12; i++) colors.add(Journal.color(i));
		assertEquals(12, colors.size());
		int alex = j.member(ALEX, "Alex").color;
		assertEquals(alex, j.member(ALEX, "Alex2").color);
		j.member(STEVE, "Steve");
		// Denied until decided; an admin always may.
		assertFalse(j.allowed(ALEX, false));
		assertTrue(j.allowed(ALEX, true));
		j.members.get(ALEX).allowed = true;
		change(j, ALEX).undone = true;
		j.save();
		Journal.flush();

		Journal k = Journal.load(dir);
		assertTrue(k.allowed(ALEX, false));
		assertFalse(k.allowed(STEVE, false));
		assertEquals("Alex2", k.members.get(ALEX).name);
		assertEquals(alex, k.members.get(ALEX).color);
		k.allowByDefault = true;
		assertTrue(k.allowed(STEVE, false));
		k.members.get(STEVE).allowed = false;
		assertFalse(k.allowed(STEVE, false));
		assertEquals(ALEX, k.entry(1).player);
		assertTrue(k.entry(1).undone);
		assertEquals(2, k.next);
	}

	@Test
	void an_unreadable_journal_is_set_aside_not_written_over(@TempDir Path dir) throws Exception {
		Files.writeString(dir.resolve("journal.json"), "{\"members\": [");
		Journal j = Journal.load(dir);
		assertTrue(j.log.isEmpty());
		assertEquals("{\"members\": [", Files.readString(dir.resolve("journal.unreadable.json")));
	}
}
