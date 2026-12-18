package massif.mod;

import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;

/**
 * The server's Massif, for its admins (G ▸ Admin…): the build log, newest first, each change by whom and when,
 * shown for everyone or one player, and undone or redone; and who may link with Massif, player by player and for
 * the players not decided for. What it shows is what the server last sent, asked again every two seconds.
 */
final class AdminScreen extends Screen {
	private static final int TEXT = 0xFFE6E6E6, DIM = 0xFF8A8A8A, W = 380, ROW = 22, BUTTON = 56;
	private static final DateTimeFormatter TODAY = DateTimeFormatter.ofPattern("HH:mm"), EARLIER = DateTimeFormatter.ofPattern("d MMM HH:mm");
	/** The players and the log as the server last sent them; null until it has. */
	static CompoundTag data;
	private final Screen back;
	private boolean players;
	private int page, ticks;
	/** The player the log is shown for (their id), or everyone. */
	private String only = "";
	/** The rows of the page shown, newest first. */
	private final List<CompoundTag> rows = new ArrayList<>();

	AdminScreen(Screen back) {
		super(Component.translatable("massif.admin"));
		this.back = back;
		Bridge.toServer(Net.op("admin"));
	}

	private int x() {
		return (width - W) / 2;
	}

	private int top() {
		return Math.max(6, (height - 62 - perPage() * ROW - 24) / 2);
	}

	private int perPage() {
		return Math.max(3, Math.min(10, (height - 62 - 24 - 12) / ROW));
	}

	private static List<CompoundTag> list(String key) {
		List<CompoundTag> out = new ArrayList<>();
		if (data != null) for (Tag t : data.getListOrEmpty(key)) if (t instanceof CompoundTag c) out.add(c);
		return out;
	}

	@Override
	protected void init() {
		int x = x(), y = top() + 14, half = (W - 4) / 2;
		addRenderableWidget(Button.builder(Component.translatable("massif.admin.log"), e -> tab(false)).bounds(x, y, half, 20).build()).active = players;
		addRenderableWidget(Button.builder(Component.translatable("massif.admin.players"), e -> tab(true)).bounds(x + half + 4, y, half, 20).build()).active = !players;
		y += 24;
		List<CompoundTag> members = list("players"), all = new ArrayList<>();
		if (players) {
			boolean byDefault = data != null && data.getBooleanOr("allowByDefault", false);
			addRenderableWidget(Button.builder(Component.translatable(byDefault ? "massif.admin.default.allowed" : "massif.admin.default.denied"), e -> permit("", byDefault ? 0 : 1)).bounds(x, y, W, 20).build());
			all.addAll(members);
		} else {
			String name = members.stream().filter(m -> m.getStringOr("id", "").equals(only)).map(m -> m.getStringOr("name", "")).findFirst().orElse(null);
			addRenderableWidget(Button.builder(name == null ? Component.translatable("massif.admin.everyone") : Component.translatable("massif.admin.only", name), e -> next(members)).bounds(x, y, W, 20).build());
			for (CompoundTag e : list("log").reversed()) if (only.isEmpty() || e.getStringOr("player", "").equals(only)) all.add(e);
		}
		int per = perPage(), pages = Math.max(1, (all.size() + per - 1) / per);
		page = Math.min(page, pages - 1);
		rows.clear();
		rows.addAll(all.subList(page * per, Math.min(all.size(), (page + 1) * per)));
		y += 24;
		for (CompoundTag r : rows) {
			Button b = players ? permission(r, data != null && data.getBooleanOr("allowByDefault", false)) : undo(r);
			b.setRectangle(BUTTON + (players ? 44 : 0), 18, x + W - BUTTON - (players ? 44 : 0), y + 1);
			addRenderableWidget(b);
			y += ROW;
		}
		y = top() + 62 + per * ROW;
		addRenderableWidget(Button.builder(Component.literal("<"), e -> turn(-1)).bounds(x, y, 30, 20).build()).active = page > 0;
		addRenderableWidget(Button.builder(Component.literal(">"), e -> turn(1)).bounds(x + 34, y, 30, 20).build()).active = page < pages - 1;
		addRenderableWidget(Button.builder(Component.translatable("massif.admin.page", page + 1, pages), e -> {}).bounds(x + 68, y, 80, 20).build()).active = false;
		addRenderableWidget(Button.builder(Component.translatable("massif.back"), e -> onClose()).bounds(x + W - 120, y, 120, 20).build());
	}

	private Button undo(CompoundTag entry) {
		boolean undone = entry.getBooleanOr("undone", false);
		CompoundTag m = Net.op(undone ? "redo" : "undo");
		m.putInt("id", entry.getIntOr("id", -1));
		return Button.builder(Component.translatable(undone ? "massif.admin.redo" : "massif.admin.undo"), e -> Bridge.toServer(m)).build();
	}

	/** Default, then allowed, then denied; an admin always may. */
	private Button permission(CompoundTag member, boolean byDefault) {
		int allowed = member.getIntOr("allowed", -1);
		boolean admin = member.getBooleanOr("admin", false);
		String key = admin ? "massif.admin.is_admin" : allowed == 1 ? "massif.admin.allowed" : allowed == 2 ? "massif.admin.viewer" : allowed == 0 ? "massif.admin.denied" : byDefault ? "massif.admin.as_default.allowed" : "massif.admin.as_default.denied";
		// Default, allowed, viewer, denied, then default again.
		Button b = Button.builder(Component.translatable(key), e -> permit(member.getStringOr("id", ""), allowed < 0 ? 1 : allowed == 1 ? 2 : allowed == 2 ? 0 : -1)).build();
		b.active = !admin;
		return b;
	}

	private void permit(String player, int allowed) {
		CompoundTag m = Net.op("permit");
		if (!player.isEmpty()) m.putString("player", player);
		m.putInt("allowed", allowed);
		Bridge.toServer(m);
	}

	/** The log shown for the next player, then everyone again. */
	private void next(List<CompoundTag> members) {
		int at = -1;
		for (int i = 0; i < members.size(); i++) if (members.get(i).getStringOr("id", "").equals(only)) at = i;
		only = at + 1 < members.size() ? members.get(at + 1).getStringOr("id", "") : "";
		page = 0;
		rebuildWidgets();
	}

	private void tab(boolean players) {
		this.players = players;
		page = 0;
		rebuildWidgets();
	}

	private void turn(int by) {
		page += by;
		rebuildWidgets();
	}

	/** The server's answer: shown at once. */
	void refresh() {
		rebuildWidgets();
	}

	@Override
	public void tick() {
		if (++ticks % 40 == 0) Bridge.toServer(Net.op("admin"));
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		int x = x(), y = top() + 62;
		g.centeredText(font, title, width / 2, top(), TEXT);
		if (data == null) g.centeredText(font, Component.translatable("massif.admin.waiting"), width / 2, y + 6, DIM);
		else if (rows.isEmpty()) g.centeredText(font, Component.translatable(players ? "massif.admin.no_players" : "massif.admin.empty"), width / 2, y + 6, DIM);
		LocalDate today = LocalDate.now();
		for (CompoundTag r : rows) {
			int color = 0xFF000000 | r.getIntOr("color", color(r.getStringOr("player", ""))), ty = y + 6;
			g.fill(x, y + 4, x + 10, y + 14, color);
			if (players) {
				g.text(font, r.getStringOr("name", ""), x + 16, ty, TEXT);
			} else {
				boolean undone = r.getBooleanOr("undone", false);
				ZonedDateTime at = Instant.ofEpochMilli(r.getLongOr("time", 0)).atZone(ZoneId.systemDefault());
				g.text(font, (at.toLocalDate().equals(today) ? TODAY : EARLIER).format(at), x + 16, ty, DIM);
				g.text(font, r.getStringOr("name", ""), x + 84, ty, undone ? DIM : color);
				int chunks = r.getIntOr("chunks", 0);
				Component what = chunks == 0 ? Component.translatable("massif.admin.blocks", r.getIntOr("blocks", 0)) : Component.translatable("massif.admin.blocks_biomes", r.getIntOr("blocks", 0), chunks);
				if (undone) what = Component.translatable("massif.admin.undone", what);
				g.text(font, what, x + 184, ty, undone ? DIM : TEXT);
			}
			y += ROW;
		}
		super.extractRenderState(g, mouseX, mouseY, partialTick);
	}

	/** A player's colour, as the server gave it, for a row of the log. */
	private static int color(String player) {
		for (CompoundTag m : list("players")) if (m.getStringOr("id", "").equals(player)) return m.getIntOr("color", 0xFFFFFF);
		return 0xFFFFFF;
	}

	@Override
	public void onClose() {
		minecraft.gui.setScreen(back);
	}

	@Override
	public boolean isPauseScreen() {
		return false;
	}
}
