package massif.mod;

import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import net.fabricmc.fabric.api.client.command.v2.ClientCommandRegistrationCallback;
import net.fabricmc.fabric.api.client.command.v2.ClientCommands;
import net.fabricmc.fabric.api.client.command.v2.FabricClientCommandSource;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;

/** {@code /massif}: what the G screen does, typed. The admin ones are checked by the server, as the screen's are. */
final class Commands {
	/** A screen to open once the chat, which closes after the command, is gone. */
	static Runnable next;

	static void register() {
		ClientCommandRegistrationCallback.EVENT.register((dispatcher, access) -> {
			LiteralArgumentBuilder<FabricClientCommandSource> root = literal("massif");
			root.executes(c -> {
				next = () -> Bridge.open(c.getSource().getClient());
				return 1;
			});
			root.then(literal("mode")
				.then(on("live", (b, s) -> mode(b, s, Bridge.Mode.LIVE)))
				.then(on("preview", (b, s) -> mode(b, s, Bridge.Mode.PREVIEW))));
			root.then(on("apply", (b, s) -> {
				if (b.busy || b.request == null || b.preview.isEmpty()) nothing(s);
				else b.applyPreview(s.getClient());
			}));
			root.then(on("discard", (b, s) -> {
				if (b.busy || b.preview.isEmpty()) nothing(s);
				else b.discardPreview(s.getClient());
			}));
			root.then(on("undo", (b, s) -> {
				Bridge.Standing st = Bridge.standing;
				if (b.busy || !b.massifOpen() && (st == null || st.undos() == 0)) nothing(s);
				else b.undo(s.getClient());
			}));
			root.then(on("redo", (b, s) -> {
				Bridge.Standing st = Bridge.standing;
				if (b.busy || !b.massifOpen() && (st == null || st.redos() == 0)) nothing(s);
				else b.redo(s.getClient());
			}));
			root.then(on("area", (b, s) -> ask(b, s, false)));
			root.then(on("whole", (b, s) -> ask(b, s, true)));
			root.then(toggle("sync", (b, s, v) -> {
				b.sync(v);
				s.sendFeedback(Component.translatable(v ? "massif.sync.on" : "massif.sync.off"));
			}));
			root.then(toggle("events", (b, s, v) -> {
				b.events = v;
				s.sendFeedback(Component.translatable(v ? "massif.events.on" : "massif.events.off"));
			}));
			root.then(toggle("collab", (b, s, v) -> {
				b.collab(v);
				s.sendFeedback(Component.translatable(v ? "massif.collab.on" : "massif.collab.off"));
			}));
			LiteralArgumentBuilder<FabricClientCommandSource> invite = literal("invite");
			// Alone: Massif's own invite link, when it hosts the map (singleplayer).
			invite.executes(c -> {
				FabricClientCommandSource s = c.getSource();
				Path file = s.getClient().gameDirectory.toPath().resolve("massif-link").resolve("invite.txt");
				try {
					String link = Files.readString(file).trim();
					s.sendFeedback(Component.translatable("massif.invite.link", Component.literal(link).withStyle(st -> st.withColor(0x55FFFF).withUnderlined(true).withClickEvent(new net.minecraft.network.chat.ClickEvent.CopyToClipboard(link)))));
				} catch (IOException e) {
					s.sendError(Component.translatable("massif.invite.no_link"));
				}
				return 1;
			});
			invite.then(ClientCommands.argument("player", StringArgumentType.word())
				.executes(c -> invite(StringArgumentType.getString(c, "player"), false))
				.then(literal("editor").executes(c -> invite(StringArgumentType.getString(c, "player"), false)))
				.then(literal("viewer").executes(c -> invite(StringArgumentType.getString(c, "player"), true))));
			root.then(invite);
			root.then(on("launch", (b, s) -> {
				if (b.request != null) b.launch(s.getClient());
				else b.request(s.getClient());
				s.sendFeedback(b.status);
			}));
			root.then(on("rejoin", (b, s) -> {
				if (b.rejoin) next = () -> b.rejoin(s.getClient());
				else nothing(s);
			}));
			root.then(literal("color").then(word("rrggbb", (s, text) -> {
				if (!text.matches("[0-9a-fA-F]{6}")) {
					s.sendError(Component.translatable("massif.command.color"));
					return;
				}
				var m = Net.op("color");
				m.putInt("color", Integer.parseInt(text, 16));
				Bridge.toServer(m);
			})));
			root.then(literal("option")
				.then(option("open", Bridge.OPEN_MASSIF, "massif.options.open"))
				.then(option("import", Bridge.IMPORT_ALWAYS, "massif.options.import")));
			root.then(literal("path").then(ClientCommands.argument("exe", StringArgumentType.greedyString()).executes(c -> {
				FabricClientCommandSource s = c.getSource();
				String typed = StringArgumentType.getString(c, "exe").replace("\"", "").trim();
				try {
					Path exe = Path.of(typed);
					if (!Files.isRegularFile(exe)) throw new IOException(typed);
					Link.chooseMassif(s.getClient().gameDirectory.toPath().resolve("config"), exe);
					s.sendFeedback(Component.literal(exe.toString()));
				} catch (IOException | RuntimeException e) {
					s.sendError(Component.translatable("massif.status.failed", String.valueOf(e.getMessage())));
				}
				return 1;
			})));
			LiteralArgumentBuilder<FabricClientCommandSource> admin = literal("admin");
			admin.executes(c -> {
				if (Bridge.standing != null && Bridge.standing.admin()) next = () -> c.getSource().getClient().gui.setScreen(new AdminScreen(null));
				else nothing(c.getSource());
				return 1;
			});
			admin.then(literal("allow").then(word("player", (s, p) -> permit(p, 1))));
			admin.then(literal("viewer").then(word("player", (s, p) -> permit(p, 2))));
			admin.then(literal("deny").then(word("player", (s, p) -> permit(p, 0))));
			admin.then(literal("default").then(word("player", (s, p) -> permit(p, -1))));
			admin.then(literal("newcomers")
				.then(literal("allow").executes(c -> permit("", 1)))
				.then(literal("deny").executes(c -> permit("", 0))));
			root.then(admin);
			dispatcher.register(root);
		});
	}

	private static LiteralArgumentBuilder<FabricClientCommandSource> literal(String name) {
		return ClientCommands.literal(name);
	}

	/** A subcommand on the link of the world played; without the mod on the server, {@link Bridge#here} says so. */
	private static LiteralArgumentBuilder<FabricClientCommandSource> on(String name, BiConsumer<Bridge, FabricClientCommandSource> run) {
		return literal(name).executes(c -> {
			Bridge b = Bridge.here(c.getSource().getClient());
			if (b != null) run.accept(b, c.getSource());
			return 1;
		});
	}

	private interface Switch {
		void set(Bridge b, FabricClientCommandSource s, boolean on);
	}

	private static LiteralArgumentBuilder<FabricClientCommandSource> toggle(String name, Switch run) {
		return literal(name).then(on("on", (b, s) -> run.set(b, s, true))).then(on("off", (b, s) -> run.set(b, s, false)));
	}

	private static com.mojang.brigadier.builder.RequiredArgumentBuilder<FabricClientCommandSource, String> word(String name, BiConsumer<FabricClientCommandSource, String> run) {
		return ClientCommands.argument(name, StringArgumentType.word()).executes(c -> {
			run.accept(c.getSource(), StringArgumentType.getString(c, name));
			return 1;
		});
	}

	private static LiteralArgumentBuilder<FabricClientCommandSource> option(String name, String key, String label) {
		LiteralArgumentBuilder<FabricClientCommandSource> out = literal(name);
		Consumer<Boolean> add = on -> out.then(literal(on ? "on" : "off").executes(c -> {
			FabricClientCommandSource s = c.getSource();
			try {
				Link.setOption(s.getClient().gameDirectory.toPath().resolve("config"), key, on);
				s.sendFeedback(Component.translatable(label, on ? CommonComponents.OPTION_ON : CommonComponents.OPTION_OFF));
			} catch (IOException e) {
				s.sendError(Component.translatable("massif.status.failed", String.valueOf(e.getMessage())));
			}
			return 1;
		}));
		add.accept(true);
		add.accept(false);
		return out;
	}

	private static void mode(Bridge b, FabricClientCommandSource s, Bridge.Mode to) {
		b.mode(s.getClient(), to);
		s.sendFeedback(Component.translatable(to == Bridge.Mode.LIVE ? "massif.mode.live" : "massif.mode.preview"));
	}

	private static void ask(Bridge b, FabricClientCommandSource s, boolean whole) {
		if (b.busy || b.asking) nothing(s);
		else {
			b.request(s.getClient(), whole);
			s.sendFeedback(b.status);
		}
	}

	private static int invite(String player, boolean viewer) {
		var m = Net.op("invite");
		m.putString("player", player);
		m.putBoolean("viewer", viewer);
		Bridge.toServer(m);
		return 1;
	}

	/** {@code player}: a name, or none for those not decided for. */
	private static int permit(String player, int allowed) {
		var m = Net.op("permit");
		if (!player.isEmpty()) m.putString("player", player);
		m.putInt("allowed", allowed);
		Bridge.toServer(m);
		return 1;
	}

	private static void nothing(FabricClientCommandSource s) {
		s.sendError(Component.translatable("massif.command.nothing"));
	}
}
