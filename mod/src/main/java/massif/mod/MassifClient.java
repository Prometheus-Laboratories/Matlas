package massif.mod;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.resources.Identifier;

/** The game's keys and what each tick does; the loader's client entry point calls in. */
public class MassifClient {
	private static final KeyMapping.Category KEYS = KeyMapping.Category.register(Identifier.fromNamespaceAndPath("massif", "massif"));
	public static final KeyMapping GOD_VIEW = new KeyMapping("key.massif.god_view", InputConstants.KEY_G, KEYS);
	/** Unbound until the player picks keys for them. */
	static final KeyMapping IMPORT_AREA = new KeyMapping("key.massif.import_area", InputConstants.UNKNOWN.getValue(), KEYS);
	static final KeyMapping IMPORT_WORLD = new KeyMapping("key.massif.import_world", InputConstants.UNKNOWN.getValue(), KEYS);

	static void tick(Minecraft mc) {
		// runSelftestClient: the game loaded with the mod in it is all that run asks.
		if (SelfTest.ON && mc.isGameLoadFinished()) {
			MassifServer.LOG.info("Massif selftest: CLIENT LOADED");
			mc.stop();
		}
		while (GOD_VIEW.consumeClick()) Bridge.open(mc);
		while (IMPORT_AREA.consumeClick()) Bridge.importKey(mc, false);
		while (IMPORT_WORLD.consumeClick()) Bridge.importKey(mc, true);
		Bridge.tickAll(mc);
		Runnable open = Commands.next;
		Commands.next = null;
		if (open != null) open.run();
	}
}
