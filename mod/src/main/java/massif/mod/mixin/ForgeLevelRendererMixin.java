package massif.mod.mixin;

import massif.mod.ForgeClient;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.LevelRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Forge has no event for adding geometry to a frame: the eyes go in before the frame's shapes are closed. */
@Mixin(LevelRenderer.class)
public class ForgeLevelRendererMixin {
	@Inject(method = "submitFeatures", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/LevelRenderer;finalizeGizmoCollection()V"))
	private void massif$eyes(LevelRenderState state, SubmitNodeCollector nodes, boolean outline, CallbackInfo ci) {
		ForgeClient.eyes(state, nodes);
	}
}
