package massif.mod;

import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.entity.player.PlayerEvent;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import net.neoforged.neoforge.event.server.ServerStoppedEvent;
import net.neoforged.neoforge.event.tick.ServerTickEvent;
import net.neoforged.neoforge.network.PacketDistributor;
import net.neoforged.neoforge.network.event.RegisterPayloadHandlersEvent;
import net.minecraft.server.level.ServerPlayer;

/** NeoForge's entry point, in the game as on a dedicated server: its events and its network, handed to the mod. */
@Mod("massif")
public class NeoForgeMod {
	public NeoForgeMod(IEventBus bus) {
		// Optional: a player without the mod still joins, and a player with it joins a server without. NeoForge splits the large ones.
		bus.addListener((RegisterPayloadHandlersEvent e) -> e.registrar("1").optional()
			.playToServer(Net.ToServer.TYPE, Net.ToServer.CODEC, (m, ctx) -> MassifServer.receive((ServerPlayer) ctx.player(), m.body()))
			.playToClient(Net.ToClient.TYPE, Net.ToClient.CODEC));
		Net.modded = p -> p.connection.hasChannel(Net.ToClient.TYPE);
		Net.toClient = PacketDistributor::sendToPlayer;
		NeoForge.EVENT_BUS.addListener((net.neoforged.neoforge.event.RegisterCommandsEvent e) -> ServerCommands.register(e.getDispatcher()));
		NeoForge.EVENT_BUS.addListener((ServerStartedEvent e) -> MassifServer.started(e.getServer()));
		NeoForge.EVENT_BUS.addListener((ServerStoppedEvent e) -> MassifServer.stopped());
		NeoForge.EVENT_BUS.addListener((ServerTickEvent.Post e) -> MassifServer.heartbeat(e.getServer()));
		NeoForge.EVENT_BUS.addListener((PlayerEvent.PlayerLoggedInEvent e) -> MassifServer.state((ServerPlayer) e.getEntity(), null));
		NeoForge.EVENT_BUS.addListener((PlayerEvent.PlayerLoggedOutEvent e) -> MassifServer.left((ServerPlayer) e.getEntity()));
	}
}
