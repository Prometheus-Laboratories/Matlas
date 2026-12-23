package massif.mod;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.FileSystemException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.locks.LockSupport;
import java.util.stream.Stream;

/**
 * The folder the game and Massif share ({@code massif-link} in the game's folder): the request the game writes
 * when G is pressed, and {@code sent.json}, which Massif writes each time it has exported a change of its map.
 * Both are written whole, moved into place, so neither side ever reads half a file.
 */
final class Link {
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

	/** The land around the player, asked of Massif. {@code area} is in chunks, {@code [x0, z0, x1, z1]} inclusive. */
	record Request(long seq, String world, String dimension, int[] area, String version) {}

	/**
	 * A change of Massif's map, exported to {@code sent}: {@code base} holds the land as imported of the chunks the game
	 * meets for the first time (null when there are none), and {@code chunks} the boxes of chunks to compare,
	 * {@code [x0, z0, x1, z1]} inclusive each (null: all of the area). {@code rebased}, {@code [x, z]} each: the chunks
	 * Massif took from the world since its last send, compared from then on with its land as taken in ({@code base}).
	 */
	record Sent(long seq, long n, Path base, Path sent, int[][] chunks, int[][] rebased) {}

	/**
	 * Where Massif looks, in blocks: its eye (above the middle of its 2D map, or a 3D view's camera), the point it
	 * looks at (the block under its pointer), and what its 2D map shows, {@code [x0, z0, x1, z1]}, or null.
	 */
	record View(double[] eye, double[] target, double[] area, int every, Integer limit, double[] center) {
		/** A view without a pace: another player's eye. */
		View(double[] eye, double[] target, double[] area) {
			this(eye, target, area, 0, null, null);
		}
	}

	/** Massif says where it looks at least every 2 s: older, it is gone. */
	static final long VIEW_ALIVE = 5000;

	final Path dir;
	private long viewTime;
	private View view;

	Link(Path dir) {
		this.dir = dir;
	}

	Path requestFile() {
		return dir.resolve("request.massiflink");
	}

	/** Writes the request, and removes the folders of the ones before: the land the server sent ({@code world-<seq>}), and Massif's exports of it. */
	void write(Request request) throws IOException {
		Files.createDirectories(dir);
		try (Stream<Path> old = Files.list(dir)) {
			for (Path p : old.filter(p -> p.getFileName().toString().matches("(base|sent|world)-\\d+(-\\d+)?") && !p.getFileName().toString().equals("world-" + request.seq())).toList()) delete(p);
		}
		Files.deleteIfExists(dir.resolve("sent.json"));
		writeWhole(requestFile(), GSON.toJson(request));
	}

	/** What Massif last told of, or null. */
	Sent sent() {
		return read(dir.resolve("sent.json"));
	}

	/** Send {@code n} of the request {@code seq}, as told in its own folder; null if it cannot be read. */
	Sent sent(long seq, long n) {
		return read(dir.resolve("sent-" + seq + "-" + n).resolve("send.json"));
	}

	private static Sent read(Path file) {
		if (!Files.isRegularFile(file)) return null;
		try {
			JsonObject o = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
			JsonElement base = o.get("base"), chunks = o.get("chunks"), rebased = o.get("rebased");
			return new Sent(o.get("seq").getAsLong(), o.get("n").getAsLong(), base == null || base.isJsonNull() ? null : Path.of(base.getAsString()), Path.of(o.get("sent").getAsString()), chunks == null || chunks.isJsonNull() ? null : GSON.fromJson(chunks, int[][].class), rebased == null || rebased.isJsonNull() ? new int[0][] : GSON.fromJson(rebased, int[][].class));
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	/** The player's Undo and Redo, for Massif to step its map's history: {@code back} counts the undos less the redos asked for the request {@code seq}. */
	void history(long seq, long back) throws IOException {
		JsonObject o = new JsonObject();
		o.addProperty("seq", seq);
		o.addProperty("back", back);
		writeWhole(dir.resolve("history.json"), GSON.toJson(o));
	}

	/** Where Massif looks, read again only once Massif wrote it again; null once Massif has not said for a while. */
	View view() {
		try {
			long time = Files.getLastModifiedTime(dir.resolve("view.json")).toMillis();
			if (System.currentTimeMillis() - time > VIEW_ALIVE) return null;
			if (time != viewTime) {
				View v = GSON.fromJson(Files.readString(dir.resolve("view.json")), View.class);
				view = v != null && v.eye() != null && v.eye().length == 3 && v.target() != null && v.target().length == 3 && (v.center() == null || v.center().length == 3) ? v : null;
				viewTime = time;
			}
			return view;
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	/** Where Massif asked to send the player ({@code teleport.json}: x, z), taken once and removed; null if it did not. */
	int[] teleport() {
		Path file = dir.resolve("teleport.json");
		try {
			JsonObject o = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
			Files.delete(file);
			return new int[] {o.get("x").getAsInt(), o.get("z").getAsInt()};
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	/** The game's time of day, weather and colours ({@code o}, made by the caller), for Massif's views to follow. */
	void events(JsonObject o, long time, float rain, float thunder) throws IOException {
		o.addProperty("time", time);
		o.addProperty("rain", rain);
		o.addProperty("thunder", thunder);
		writeWhole(dir.resolve("events.json"), GSON.toJson(o));
	}

	private long progressAt;

	/**
	 * How much of the land asked for is in ({@code progress.json}: seq, sent, total), for Massif to show, four times a
	 * second at most; removed once all is in. On the thread writing the land.
	 */
	void progress(long seq, int sent, int total, boolean done) throws IOException {
		Path file = dir.resolve("progress.json");
		if (done) {
			Files.deleteIfExists(file);
			return;
		}
		long now = System.currentTimeMillis();
		if (now - progressAt < 250) return;
		progressAt = now;
		JsonObject o = new JsonObject();
		o.addProperty("seq", seq);
		o.addProperty("sent", sent);
		o.addProperty("total", total);
		writeWhole(file, GSON.toJson(o));
	}

	/** Whether Massif cancelled the land {@code seq} coming in ({@code cancel.json}), taken once and removed with the progress. */
	boolean cancelled(long seq) {
		Path file = dir.resolve("cancel.json");
		if (!Files.exists(file)) return false;
		try {
			long asked = JsonParser.parseString(Files.readString(file)).getAsJsonObject().get("seq").getAsLong();
			Files.delete(file);
			if (asked == seq) Files.deleteIfExists(dir.resolve("progress.json"));
			return asked == seq;
		} catch (IOException | RuntimeException e) {
			return false;
		}
	}

	/** A change of Massif's map for the other editors ({ live-out/<seq>.mdlt}). */
	record Out(long seq, byte[] data) {}

	/** Live collab is on: unsaid for a few seconds, Massif takes it for off. */
	void liveOn() throws IOException {
		Files.createDirectories(dir);
		writeWhole(dir.resolve("live.on"), "");
	}

	void liveOff() throws IOException {
		Files.deleteIfExists(dir.resolve("live.on"));
	}

	/** What a session before left, gone. */
	void liveClear() throws IOException {
		delete(dir.resolve("live-out"));
		delete(dir.resolve("live-in"));
	}

	/** Massif's changes waiting, in order, taken. */
	List<Out> liveOut() throws IOException {
		Path out = dir.resolve("live-out");
		if (!Files.isDirectory(out)) return List.of();
		List<Out> all = new ArrayList<>();
		try (Stream<Path> files = Files.list(out)) {
			for (Path p : files.filter(p -> p.getFileName().toString().matches("\\d+\\.mdlt")).toList()) {
				String name = p.getFileName().toString();
				all.add(new Out(Long.parseLong(name.substring(0, name.length() - 5)), Files.readAllBytes(p)));
				Files.delete(p);
			}
		}
		all.sort(Comparator.comparingLong(Out::seq));
		return all;
	}

	/** For Massif, the { n}th thing from the server: another's change, or ({ data} null) that its own { seq} came back. */
	void liveIn(long n, long seq, byte[] data) throws IOException {
		Path in = dir.resolve("live-in");
		Files.createDirectories(in);
		Path file = in.resolve(data == null ? n + "-" + seq + ".ack" : n + ".mdlt");
		Path tmp = in.resolve(n + ".tmp");
		Files.write(tmp, data == null ? new byte[0] : data);
		Files.move(tmp, file, StandardCopyOption.ATOMIC_MOVE);
	}

	/** Writes a file at once: a reader sees the old or the new, never a part. */
	static void writeWhole(Path file, String text) throws IOException {
		Path tmp = file.resolveSibling(file.getFileName() + ".tmp");
		Files.writeString(tmp, text);
		// Windows refuses to replace a file while Massif reads it: again for up to 100 ms (the game's own thread waits).
		for (int tries = 0; ; tries++) {
			try {
				Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
				return;
			} catch (FileSystemException e) {
				if (tries == 20) throw e;
				LockSupport.parkNanos(5_000_000);
			}
		}
	}

	static void delete(Path p) throws IOException {
		if (!Files.exists(p)) return;
		try (Stream<Path> all = Files.walk(p)) {
			for (Path q : all.sorted(Comparator.reverseOrder()).toList()) Files.delete(q);
		}
	}

	/** Copies a folder over another, which is removed first. */
	static void copy(Path from, Path to) throws IOException {
		delete(to);
		try (Stream<Path> all = Files.walk(from)) {
			for (Path p : all.toList()) {
				Path q = to.resolve(from.relativize(p).toString());
				if (Files.isDirectory(p)) Files.createDirectories(q);
				else Files.copy(p, q);
			}
		}
	}

	/** Massif's executable: {@code MASSIF_EXE}, or the one chosen before ({@code config/massif.json}); null if neither. */
	static Path massif(Path config) {
		String env = System.getenv("MASSIF_EXE");
		if (env != null && !env.isBlank()) return Path.of(env);
		try {
			Path p = Path.of(config(config).get("massif").getAsString());
			return Files.isRegularFile(p) ? p : null;
		} catch (RuntimeException e) {
			return null;
		}
	}

	/** What {@code config/massif.json} holds; empty if there is none or it cannot be read. */
	private static JsonObject config(Path config) {
		try {
			return JsonParser.parseString(Files.readString(config.resolve("massif.json"))).getAsJsonObject();
		} catch (IOException | RuntimeException e) {
			return new JsonObject();
		}
	}

	private static void save(Path config, JsonObject o) throws IOException {
		Files.createDirectories(config);
		writeWhole(config.resolve("massif.json"), GSON.toJson(o));
	}

	/** An On/Off option of {@code config/massif.json}, {@code unset} while never set. */
	static boolean option(Path config, String name, boolean unset) {
		try {
			return config(config).get(name).getAsBoolean();
		} catch (RuntimeException e) {
			return unset;
		}
	}

	static void setOption(Path config, String name, boolean on) throws IOException {
		JsonObject o = config(config);
		o.addProperty(name, on);
		save(config, o);
	}

	/** The system's own file picker (the game has none, and no AWT): Massif's executable picked, or null. Blocks. */
	static Path pickMassif() throws IOException, InterruptedException {
		String os = System.getProperty("os.name").toLowerCase(java.util.Locale.ROOT);
		String[] command = os.contains("win")
			? new String[] {"powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = 'Massif'; $d.Filter = 'Massif|*.exe'; if ($d.ShowDialog() -eq 'OK') { $d.FileName }"}
			: os.contains("mac") ? new String[] {"osascript", "-e", "POSIX path of (choose application with prompt \"Massif\")"} : new String[] {"zenity", "--file-selection", "--title=Massif"};
		Process p = new ProcessBuilder(command).redirectErrorStream(true).start();
		String out = new String(p.getInputStream().readAllBytes()).trim();
		if (p.waitFor() != 0 || out.isEmpty()) return null;
		Path picked = Path.of(out);
		// A Mac app is a folder: its executable is inside.
		Path inApp = picked.resolve("Contents/MacOS/Massif");
		return Files.isRegularFile(inApp) ? inApp : picked;
	}

	static void chooseMassif(Path config, Path exe) throws IOException {
		JsonObject o = config(config);
		o.addProperty("massif", exe.toString());
		save(config, o);
	}
}
