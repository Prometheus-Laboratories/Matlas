package massif.mod.mixin;

import massif.mod.MassifServer;
import net.minecraft.core.BlockPos;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Every block a server's world replaces, whoever replaces it: its chunk goes to the Massifs kept in sync (see {@link MassifServer#touched}). */
@Mixin(LevelChunk.class)
abstract class LevelChunkMixin {
	@Inject(method = "setBlockState", at = @At("RETURN"))
	private void massif$touched(BlockPos pos, BlockState state, int flags, CallbackInfoReturnable<BlockState> cir) {
		LevelChunk chunk = (LevelChunk) (Object) this;
		BlockState old = cir.getReturnValue();
		// Null: nothing changed. A block's state alone changing is mostly the world ticking (crops growing, leaves, water
		// levels, redstone), which would send chunks every beat for nothing.
		// shortcut: a slab doubled, snow piled or a door opened comes only with the chunk's next change of block; list the properties that tick if it matters.
		if (old != null && old.getBlock() != state.getBlock() && chunk.getLevel() instanceof ServerLevel level) MassifServer.touched(level, chunk.getPos().pack());
	}
}
