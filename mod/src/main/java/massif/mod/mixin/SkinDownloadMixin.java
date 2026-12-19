package massif.mod.mixin;

import com.mojang.blaze3d.platform.NativeImage;
import massif.mod.Players;
import net.minecraft.client.renderer.texture.SkinTextureDownloader;
import net.minecraft.core.ClientAsset;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Each downloaded skin, before the game hands its pixels to the graphics card. */
@Mixin(SkinTextureDownloader.class)
public class SkinDownloadMixin {
	@Inject(method = "registerTextureInManager", at = @At("HEAD"))
	private void massif$keep(ClientAsset.Texture texture, NativeImage image, CallbackInfoReturnable<?> info) {
		Players.downloaded(texture.texturePath(), image);
	}
}
