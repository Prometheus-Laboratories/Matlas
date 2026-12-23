package massif.mod.mixin;

import io.netty.channel.ChannelFuture;
import java.util.List;
import net.minecraft.server.network.ServerConnectionListener;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** The server's listening sockets, for Massifs to join through the game's port (see {@code Remote}). */
@Mixin(ServerConnectionListener.class)
public interface ServerConnectionListenerAccess {
	@Accessor("channels")
	List<ChannelFuture> massif$channels();
}
