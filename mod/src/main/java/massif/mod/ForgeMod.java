package massif.mod;

import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.resources.Identifier;
import net.minecraft.server.level.ServerPlayer;
import net.minecraftforge.event.TickEvent;
import net.minecraftforge.event.entity.player.PlayerEvent;
import net.minecraftforge.event.server.ServerStartedEvent;
import net.minecraftforge.event.server.ServerStoppedEvent;
import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.javafmlmod.FMLJavaModLoadingContext;
import net.minecraftforge.fml.loading.FMLEnvironment;
import net.minecraftforge.network.Channel;
import net.minecraftforge.network.ChannelBuilder;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.function.Consumer;

/** Forge's entry point, in the game as on a dedicated server: its events and its network, handed to the mod. */
@Mod("massif")
public class ForgeMod {
	/** What the game does with the server's messages: set by {@link ForgeClient}. */
	static Consumer<CompoundTag> fromServer = m -> {};
	private static final Map<UUID, Parts.Joiner> fromPlayers = new HashMap<>();
	private static final Parts.Joiner FROM_SERVER = new Parts.Joiner();
	/** Forge does not split large messages: they travel in {@link Parts}. Optional on both sides. */
	static final Channel<CustomPacketPayload> CHANNEL = ChannelBuilder.named(Identifier.fromNamespaceAndPath("massif", "net")).optional()
		.payloadChannel().play()
		.serverbound().addMain(Parts.Up.TYPE, Parts.Up.CODEC.cast(), (p, ctx) -> {
			ServerPlayer from = ctx.getSender();
			fromPlayers.computeIfAbsent(from.getUUID(), id -> new Parts.Joiner()).add(p.last(), p.bytes(), Net.ToServer.CODEC, m -> MassifServer.receive(from, m.body()));
		})
		.clientbound().addMain(Parts.Down.TYPE, Parts.Down.CODEC.cast(), (p, ctx) -> FROM_SERVER.add(p.last(), p.bytes(), Net.ToClient.CODEC, m -> fromServer.accept(m.body())))
		.build();

	public ForgeMod(FMLJavaModLoadingContext context) {
		Net.modded = p -> CHANNEL.isRemotePresent(p.connection.getConnection());
		Net.toClient = (p, m) -> Parts.split(Net.ToClient.CODEC, m, Parts.DOWN, (last, bytes) -> CHANNEL.send(new Parts.Down(last, bytes), p.connection.getConnection()));
		net.minecraftforge.event.RegisterCommandsEvent.BUS.addListener(e -> ServerCommands.register(e.getDispatcher()));
		ServerStartedEvent.BUS.addListener(e -> MassifServer.started(e.getServer()));
		ServerStoppedEvent.BUS.addListener(e -> MassifServer.stopped());
		TickEvent.ServerTickEvent.Post.BUS.addListener(e -> MassifServer.heartbeat(e.server()));
		PlayerEvent.PlayerLoggedInEvent.BUS.addListener(e -> {
			if (e.getEntity() instanceof ServerPlayer p) MassifServer.state(p, null);
		});
		PlayerEvent.PlayerLoggedOutEvent.BUS.addListener(e -> {
			if (!(e.getEntity() instanceof ServerPlayer p)) return;
			fromPlayers.remove(p.getUUID());
			MassifServer.left(p);
		});
		if (FMLEnvironment.dist.isClient()) ForgeClient.init();
	}
}
