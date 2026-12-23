package massif.mod;

import com.mojang.brigadier.CommandDispatcher;
import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.context.CommandContext;
import java.util.List;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.network.chat.Component;
import net.minecraft.server.level.ServerPlayer;

/**
 * The server's own commands, for the Massifs that join through its port ({@link Remote}): from the console as from the
 * chat of an operator or an editor, who lets in or refuses one who waits; and for the player a Massif names, who
 * confirms it is theirs.
 */
final class ServerCommands {
	private ServerCommands() {}

	static void register(CommandDispatcher<CommandSourceStack> d) {
		d.register(Commands.literal("massif-allow")
			.then(Commands.argument("who", word()).executes(c -> allow(c, false))
				.then(Commands.literal("editor").executes(c -> allow(c, false)))
				.then(Commands.literal("viewer").executes(c -> allow(c, true)))));
		d.register(Commands.literal("massif-deny")
			.then(Commands.argument("who", word()).executes(c -> {
				Remote r = denied(c.getSource()) ? null : find(c);
				if (r == null) return 0;
				r.deny(by(c.getSource()));
				c.getSource().sendSuccess(() -> Component.translatableWithFallback("massif.remote.refused", "Refused %s.", r.name), true);
				return 1;
			})));
		d.register(Commands.literal("massif-queue").executes(c -> {
			if (denied(c.getSource())) return 0;
			List<Remote> waiting = Remote.waiting();
			if (waiting.isEmpty()) c.getSource().sendSuccess(() -> Component.translatableWithFallback("massif.remote.none", "No one waits to work with Massif here."), false);
			for (Remote r : waiting) c.getSource().sendSuccess(() -> Component.literal("#" + r.number + " " + r.name + (r.confirmed ? "" : " (?)")), false);
			return waiting.size();
		}));
		d.register(Commands.literal("massif-confirm").then(Commands.argument("code", word()).executes(c -> {
			ServerPlayer p = c.getSource().getPlayer();
			if (p == null || !Remote.confirm(p, StringArgumentType.getString(c, "code"))) {
				c.getSource().sendFailure(Component.translatableWithFallback("massif.remote.no_code", "No Massif waits for that."));
				return 0;
			}
			c.getSource().sendSuccess(() -> Component.translatableWithFallback("massif.remote.confirmed", "Your Massif is known here now."), false);
			return 1;
		})));
	}

	/** A word: 26.4 takes only its own argument types, which it can send to the game. */
	private static com.mojang.brigadier.arguments.ArgumentType<String> word() {
		//? if >=26.4 {
		/*return net.minecraft.commands.arguments.StringArgument.word();
		*///?} else {
		return StringArgumentType.word();
		//?}
	}

	/** The console, an operator, or an editor. */
	private static boolean mayLetIn(CommandSourceStack s) {
		ServerPlayer p = s.getPlayer();
		return p == null || Remote.mayLetIn(s.getServer(), p.getUUID(), p.getPlainTextName());
	}

	/** Said and true when not the console, an operator or an editor: the game sends no custom check with its commands. */
	private static boolean denied(CommandSourceStack s) {
		if (mayLetIn(s)) return false;
		s.sendFailure(Component.translatableWithFallback("massif.remote.may_not", "Only operators and editors let people work with Massif here."));
		return true;
	}

	private static String by(CommandSourceStack s) {
		return s.getPlayer() != null ? s.getPlayer().getPlainTextName() : "the console";
	}

	private static Remote find(CommandContext<CommandSourceStack> c) {
		String who = StringArgumentType.getString(c, "who");
		Remote r = Remote.waiting(who);
		if (r == null) c.getSource().sendFailure(Component.translatableWithFallback("massif.remote.not_waiting", "%s does not wait to work with Massif here.", who));
		return r;
	}

	private static int allow(CommandContext<CommandSourceStack> c, boolean viewer) {
		Remote r = denied(c.getSource()) ? null : find(c);
		if (r == null) return 0;
		r.allow(viewer, by(c.getSource()));
		c.getSource().sendSuccess(() -> Component.translatableWithFallback(viewer ? "massif.remote.let_in_viewer" : "massif.remote.let_in_editor", viewer ? "Let %s in to watch." : "Let %s in to edit.", r.name), true);
		return 1;
	}
}
