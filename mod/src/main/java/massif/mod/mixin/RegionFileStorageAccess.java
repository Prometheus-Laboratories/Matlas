package massif.mod.mixin;

import java.io.IOException;
import java.nio.file.Path;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;

/** A region folder opened and written from outside the game's storage package. */
@Mixin(RegionFileStorage.class)
public interface RegionFileStorageAccess {
	@Invoker("<init>")
	static RegionFileStorage massif$open(RegionStorageInfo info, Path folder, boolean sync) {
		throw new AssertionError();
	}

	@Invoker("write")
	void massif$write(ChunkPos pos, CompoundTag chunk) throws IOException;
}
