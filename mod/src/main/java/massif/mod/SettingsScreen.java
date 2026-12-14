package massif.mod;

import com.mojang.blaze3d.platform.InputConstants;
import java.io.IOException;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;

/** The link's options: what opening the menu does, and Massif's keys (also in the game's Controls). */
final class SettingsScreen extends Screen {
	private static final int W = 240;
	private final Screen back;
	/** The key being picked, or null. */
	private KeyMapping picking;

	SettingsScreen(Screen back) {
		super(Component.translatable("massif.options.title"));
		this.back = back;
	}

	@Override
	protected void init() {
		int x = (width - W) / 2, y = top() + 14;
		option(x, y, Bridge.OPEN_MASSIF, "massif.options.open");
		option(x, y += 24, Bridge.IMPORT_ALWAYS, "massif.options.import");
		for (KeyMapping key : new KeyMapping[] {MassifClient.GOD_VIEW, MassifClient.IMPORT_AREA, MassifClient.IMPORT_WORLD}) {
			Component bound = key == picking ? Component.literal("> … <") : key.getTranslatedKeyMessage();
			addRenderableWidget(Button.builder(Component.translatable(key.getName()).append(": ").append(bound), e -> {
				picking = key;
				rebuildWidgets();
			}).bounds(x, y += 24, W, 20).tooltip(Tooltip.create(Component.translatable("massif.options.key.tip"))).build());
		}
		addRenderableWidget(Button.builder(Component.translatable("massif.options.done"), e -> onClose()).bounds(x, y + 28, W, 20).build());
	}

	/** An On/Off button for an option of {@code config/massif.json}. */
	private void option(int x, int y, String name, String label) {
		boolean on = Bridge.option(minecraft, name);
		addRenderableWidget(Button.builder(Component.translatable(label, on ? CommonComponents.OPTION_ON : CommonComponents.OPTION_OFF), e -> {
			try {
				Link.setOption(minecraft.gameDirectory.toPath().resolve("config"), name, !on);
			} catch (IOException error) {
				minecraft.player.sendOverlayMessage(Component.translatable("massif.status.failed", String.valueOf(error.getMessage())));
			}
			rebuildWidgets();
		}).bounds(x, y, W, 20).tooltip(Tooltip.create(Component.translatable(label + ".tip"))).build());
	}

	@Override
	public boolean keyPressed(KeyEvent e) {
		if (picking == null) return super.keyPressed(e);
		picking.setKey(e.isEscape() ? InputConstants.UNKNOWN : InputConstants.getKey(e));
		picking = null;
		KeyMapping.resetMapping();
		minecraft.options.save();
		rebuildWidgets();
		return true;
	}

	private int top() {
		return Math.max(8, (height - 14 - 6 * 24) / 2);
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		g.centeredText(font, title, width / 2, top(), 0xFFE6E6E6);
		super.extractRenderState(g, mouseX, mouseY, partialTick);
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
