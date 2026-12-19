package massif.mod;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** A screen of the link: drawn under and over its buttons, whatever the game's version passes to draw with. */
abstract class MassifScreen extends Screen {
	MassifScreen(Component title) {
		super(title);
	}

	/** Drawn before the buttons. */
	void under(GuiGraphicsExtractor g) {
	}

	/** Drawn after the buttons. */
	void over(GuiGraphicsExtractor g) {
	}

	//? if >=26.4 {
	/*@Override
	public void extractRenderState(GuiGraphicsExtractor g) {
		under(g);
		super.extractRenderState(g);
		over(g);
	}
	*///?} else {
	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		under(g);
		super.extractRenderState(g, mouseX, mouseY, partialTick);
		over(g);
	}
	//?}

	@Override
	public boolean isPauseScreen() {
		return false;
	}
}
