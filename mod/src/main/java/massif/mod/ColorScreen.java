package massif.mod;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractSliderButton;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;

/** The player's colour, picked as red, green and blue; saved, the server keeps it and everyone sees it. */
final class ColorScreen extends Screen {
	private static final int W = 240;
	private final Screen back;
	private int color = Bridge.color();

	ColorScreen(Screen back) {
		super(Component.translatable("massif.color"));
		this.back = back;
	}

	@Override
	protected void init() {
		int x = (width - W) / 2, y = top() + 34, half = (W - 4) / 2;
		channel(x, y, "massif.color.red", 16);
		channel(x, y += 24, "massif.color.green", 8);
		channel(x, y += 24, "massif.color.blue", 0);
		addRenderableWidget(Button.builder(Component.translatable("massif.color.save"), e -> {
			CompoundTag m = Net.op("color");
			m.putInt("color", color);
			Bridge.toServer(m);
			onClose();
		}).bounds(x, y += 28, half, 20).build());
		addRenderableWidget(Button.builder(Component.translatable("massif.color.cancel"), e -> onClose()).bounds(x + half + 4, y, half, 20).build());
	}

	/** A slider over one byte of the colour, {@code shift} bits up. */
	private void channel(int x, int y, String label, int shift) {
		addRenderableWidget(new AbstractSliderButton(x, y, W, 20, Component.empty(), (color >> shift & 255) / 255.0) {
			{
				updateMessage();
			}

			@Override
			protected void updateMessage() {
				setMessage(Component.translatable(label, color >> shift & 255));
			}

			@Override
			protected void applyValue() {
				color = color & ~(255 << shift) | (int) Math.round(value * 255) << shift;
			}
		});
	}

	private int top() {
		return Math.max(8, (height - 34 - 4 * 24) / 2);
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		int top = top();
		g.centeredText(font, title, width / 2, top, 0xFFE6E6E6);
		g.fill(width / 2 - 30, top + 13, width / 2 + 30, top + 29, 0xFF000000 | color);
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
