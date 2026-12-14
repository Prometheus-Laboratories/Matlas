//? if fabric {
package massif.mod;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.command.v2.ClientCommandRegistrationCallback;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.keymapping.v1.KeyMappingHelper;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayConnectionEvents;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayNetworking;
import net.fabricmc.fabric.api.client.rendering.v1.level.LevelRenderEvents;
import net.minecraft.client.Minecraft;

/** Fabric's client entry point: G and the other keys, the commands, the server's answers, each frame's players and eyes. */
public class FabricClient implements ClientModInitializer {
	@Override
	public void onInitializeClient() {
		KeyMappingHelper.registerKeyMapping(MassifClient.GOD_VIEW);
		KeyMappingHelper.registerKeyMapping(MassifClient.IMPORT_AREA);
		KeyMappingHelper.registerKeyMapping(MassifClient.IMPORT_WORLD);
		Net.served = () -> ClientPlayNetworking.canSend(Net.ToServer.TYPE);
		Net.toServer = ClientPlayNetworking::send;
		ClientCommandRegistrationCallback.EVENT.register((dispatcher, access) -> Commands.register(dispatcher, s -> new Commands.Source(s.getClient(), s::sendFeedback, s::sendError)));
		ClientPlayNetworking.registerGlobalReceiver(Net.ToClient.TYPE, (m, ctx) -> Bridge.fromServer(ctx.client(), m.body()));
		ClientPlayConnectionEvents.DISCONNECT.register((handler, mc) -> mc.execute(Bridge::disconnected));
		ClientTickEvents.END_CLIENT_TICK.register(MassifClient::tick);
		LevelRenderEvents.END_MAIN.register(context -> Players.drawn(Minecraft.getInstance()));
		// Within the game's own collection of the frame's shapes and models.
		LevelRenderEvents.BEFORE_GIZMOS.register(context -> Bridge.eyes(Minecraft.getInstance(), context.levelState().cameraRenderState.pos, context.poseStack(), context.submitNodeCollector()));
	}
}
//?}
