package massif.mod;

import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;

/** What the game's versions name differently on the client; the rest of the mod calls these. */
final class Compat {
	static Screen screen(Minecraft mc) {
		//? if >=26.2 {
		return mc.gui.screen();
		//?} else {
		/*return mc.screen;
		*///?}
	}

	static void setScreen(Minecraft mc, Screen screen) {
		//? if >=26.2 {
		mc.gui.setScreen(screen);
		//?} else {
		/*mc.setScreen(screen);
		*///?}
	}

	static Camera camera(Minecraft mc) {
		//? if >=26.2 {
		return mc.gameRenderer.mainCamera();
		//?} else {
		/*return mc.gameRenderer.getMainCamera();
		*///?}
	}
}
