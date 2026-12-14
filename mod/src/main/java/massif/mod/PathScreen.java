package massif.mod;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** Where Massif's executable is: typed, pasted or browsed to, and kept in {@code config/massif.json}. */
final class PathScreen extends Screen {
	private static final int W = 300;
	private final Screen back;
	private EditBox box;
	/** The path as typed, kept when the window is resized; null before the screen is first laid out. */
	private String path;
	private Component error = Component.empty();

	PathScreen(Screen back) {
		super(Component.translatable("massif.path"));
		this.back = back;
	}

	@Override
	protected void init() {
		int x = (width - W) / 2, y = top() + 14, third = (W - 8) / 3;
		if (path == null) {
			Path known = Link.massif(config());
			path = known == null ? "" : known.toString();
		}
		box = addRenderableWidget(new EditBox(font, x, y, W, 20, title));
		box.setMaxLength(1024);
		box.setValue(path);
		box.setResponder(s -> path = s);
		setInitialFocus(box);
		addRenderableWidget(Button.builder(Component.translatable("massif.path.browse"), e -> browse()).bounds(x, y += 24, third, 20).build());
		addRenderableWidget(Button.builder(Component.translatable("massif.path.save"), e -> save()).bounds(x + third + 4, y, third, 20).build());
		addRenderableWidget(Button.builder(Component.translatable("massif.path.cancel"), e -> onClose()).bounds(x + 2 * (third + 4), y, third, 20).build());
	}

	private Path config() {
		return minecraft.gameDirectory.toPath().resolve("config");
	}

	/** The system's file picker, what it picks put in the box. */
	private void browse() {
		CompletableFuture.supplyAsync(() -> {
			try {
				return Link.pickMassif();
			} catch (IOException | InterruptedException e) {
				throw new CompletionException(e);
			}
		}).whenCompleteAsync((picked, failed) -> {
			if (failed != null) error = Component.translatable("massif.status.failed", String.valueOf(failed.getCause().getMessage()));
			else if (picked != null) box.setValue(picked.toString());
		}, minecraft);
	}

	private void save() {
		try {
			// Windows' "Copy as path" puts quotes around it.
			Path exe = Path.of(path.strip().replace("\"", ""));
			if (!Files.isRegularFile(exe)) {
				error = Component.translatable("massif.path.missing");
				return;
			}
			Link.chooseMassif(config(), exe);
			onClose();
		} catch (IOException | InvalidPathException e) {
			error = Component.translatable("massif.status.failed", String.valueOf(e.getMessage()));
		}
	}

	private int top() {
		return Math.max(8, (height - 80) / 2);
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		int top = top();
		g.centeredText(font, title, width / 2, top, 0xFFE6E6E6);
		g.textWithWordWrap(font, error, (width - W) / 2, top + 64, W, 0xFFFF7070);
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
