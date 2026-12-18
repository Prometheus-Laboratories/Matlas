package massif.mod;

import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.LevelRenderState;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraftforge.client.event.ClientPlayerNetworkEvent;
import net.minecraftforge.client.event.RegisterClientCommandsEvent;
import net.minecraftforge.client.event.RegisterKeyMappingsEvent;
import net.minecraftforge.event.TickEvent;

/** Forge's client side: G and the other keys, the commands, the server's answers, each frame's players and eyes. */
public class ForgeClient {
	static void init() {
		RegisterKeyMappingsEvent.BUS.addListener(e -> {
			e.register(MassifClient.GOD_VIEW);
			e.register(MassifClient.IMPORT_AREA);
			e.register(MassifClient.IMPORT_WORLD);
		});
		ForgeMod.fromServer = m -> Bridge.fromServer(Minecraft.getInstance(), m);
		Net.served = () -> Minecraft.getInstance().getConnection() != null && ForgeMod.CHANNEL.isRemotePresent(Minecraft.getInstance().getConnection().getConnection());
		Net.toServer = m -> Parts.split(Net.ToServer.CODEC, m, Parts.UP, (last, bytes) -> ForgeMod.CHANNEL.send(new Parts.Up(last, bytes), Minecraft.getInstance().getConnection().getConnection()));
		RegisterClientCommandsEvent.BUS.addListener(e -> Commands.register(e.getDispatcher(),
			s -> new Commands.Source(Minecraft.getInstance(), said -> s.sendSuccess(() -> said, false), s::sendFailure)));
		ClientPlayerNetworkEvent.LoggingOut.BUS.addListener(e -> Minecraft.getInstance().execute(Bridge::disconnected));
		TickEvent.ClientTickEvent.Post.BUS.addListener(e -> MassifClient.tick(Minecraft.getInstance()));
		TickEvent.RenderTickEvent.Post.BUS.addListener(e -> Players.drawn(Minecraft.getInstance()));
	}

	/** From the mixin, within the game's own collection of the frame's shapes and models. */
	public static void eyes(LevelRenderState state, SubmitNodeCollector nodes) {
		Bridge.eyes(Minecraft.getInstance(), state.cameraRenderState.pos, new PoseStack(), nodes);
	}
}
