package massif.mod.mixin;

import massif.mod.MassifServer;
import net.minecraft.server.level.ServerLevel;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The world changing by itself, its random ticks (with snow and ice) and scheduled ones (see {@link MassifServer#natural}). */
@Mixin(ServerLevel.class)
abstract class ServerLevelMixin {
	@Inject(method = {"tickChunk", "tickBlock", "tickFluid"}, at = @At("HEAD"))
	private void massif$natural(CallbackInfo ci) {
		MassifServer.natural++;
	}

	@Inject(method = {"tickChunk", "tickBlock", "tickFluid"}, at = @At("RETURN"))
	private void massif$natural_done(CallbackInfo ci) {
		MassifServer.natural--;
	}
}
