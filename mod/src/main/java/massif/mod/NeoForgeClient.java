package massif.mod;

import net.minecraft.client.Minecraft;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ClientPlayerNetworkEvent;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.client.event.RegisterClientCommandsEvent;
import net.neoforged.neoforge.client.event.RegisterKeyMappingsEvent;
import net.neoforged.neoforge.client.event.RenderLevelStageEvent;
import net.neoforged.neoforge.client.event.SubmitCustomGeometryEvent;
import net.neoforged.neoforge.client.network.ClientPacketDistributor;
import net.neoforged.neoforge.client.network.event.RegisterClientPayloadHandlersEvent;
import net.neoforged.neoforge.common.NeoForge;

/** NeoForge's client entry point: G and the other keys, the commands, the server's answers, each frame's players and eyes. */
@Mod(value = "massif", dist = Dist.CLIENT)
public class NeoForgeClient {
	public NeoForgeClient(IEventBus bus) {
		bus.addListener((RegisterKeyMappingsEvent e) -> {
			e.register(MassifClient.GOD_VIEW);
			e.register(MassifClient.IMPORT_AREA);
			e.register(MassifClient.IMPORT_WORLD);
		});
		bus.addListener((RegisterClientPayloadHandlersEvent e) -> e.register(Net.ToClient.TYPE, (m, ctx) -> Bridge.fromServer(Minecraft.getInstance(), m.body())));
		Net.served = () -> Minecraft.getInstance().getConnection() != null && Minecraft.getInstance().getConnection().hasChannel(Net.ToServer.TYPE);
		Net.toServer = ClientPacketDistributor::sendToServer;
		NeoForge.EVENT_BUS.addListener((RegisterClientCommandsEvent e) -> Commands.register(e.getDispatcher(),
			s -> new Commands.Source(Minecraft.getInstance(), said -> s.sendSuccess(() -> said, false), s::sendFailure)));
		NeoForge.EVENT_BUS.addListener((ClientPlayerNetworkEvent.LoggingOut e) -> Minecraft.getInstance().execute(Bridge::disconnected));
		NeoForge.EVENT_BUS.addListener((ClientTickEvent.Post e) -> MassifClient.tick(Minecraft.getInstance()));
		NeoForge.EVENT_BUS.addListener((RenderLevelStageEvent.AfterLevel e) -> Players.drawn(Minecraft.getInstance()));
		// Within the game's own collection of the frame's shapes and models.
		NeoForge.EVENT_BUS.addListener((SubmitCustomGeometryEvent e) -> Bridge.eyes(Minecraft.getInstance(), e.getLevelRenderState().cameraRenderState.pos, e.getPoseStack(), e.getSubmitNodeCollector()));
	}
}
