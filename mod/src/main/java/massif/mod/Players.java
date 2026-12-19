package massif.mod;

import com.google.gson.JsonPrimitive;
import com.mojang.blaze3d.vertex.PoseStack;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.atomic.AtomicReference;
import java.util.concurrent.locks.LockSupport;
import com.mojang.blaze3d.platform.NativeImage;
import massif.mod.mixin.LivingEntityRendererAccess;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.geom.ModelLayers;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.player.PlayerModelType;
import org.joml.Vector3f;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The players the game sees, sent to Massif live, each frame: a socket on this computer only, its port in the link
 * folder ({@code players.port}), and a line of JSON a frame, {@code {"dimension", "players": [{"id", "name", "skin",
 * "at": [x, y, z], "quads": [...]}]}}. {@code quads} are the faces of the player's model as the game draws it this
 * frame (its pose, turned, crouching, swimming, lying), 4 corners each of {@code x, y, z, u, v}: the corners in blocks
 * from {@code at}, the skin's coordinates from 0 to 1. Their skin is in {@code skins/<skin>.png}, written once.
 */
public final class Players {
	private static final Logger LOG = LoggerFactory.getLogger("massif");
	private static final List<Socket> clients = new CopyOnWriteArrayList<>();
	/** The frame Massif has yet to be sent: only the latest, a Massif slow to read misses those between. */
	private static final AtomicReference<byte[]> next = new AtomicReference<>();
	private static final Set<String> skins = new HashSet<>();
	private static ServerSocket server;
	private static Thread writer;
	private static volatile byte[] last = new byte[0];
	private static PlayerModel wide, slim;

	/** Opens the socket Massif connects to, once, its port written into the link folder {@code dir}. */
	static void open(Path dir) {
		if (server != null) return;
		try {
			server = new ServerSocket(0, 4, InetAddress.getLoopbackAddress());
			Files.createDirectories(dir);
			Link.writeWhole(dir.resolve("players.port"), String.valueOf(server.getLocalPort()));
		} catch (IOException e) {
			LOG.warn("Massif: players not shown live", e);
			return;
		}
		writer = Thread.ofPlatform().daemon().name("Massif players").start(() -> {
			while (true) {
				byte[] frame = next.getAndSet(null);
				if (frame == null) {
					LockSupport.park();
					continue;
				}
				for (Socket s : clients) {
					try {
						OutputStream out = s.getOutputStream();
						out.write(frame);
						out.flush();
					} catch (IOException e) {
						clients.remove(s);
						try {
							s.close();
						} catch (IOException ignored) {
						}
					}
				}
			}
		});
		Thread.ofPlatform().daemon().name("Massif players' socket").start(() -> {
			while (true) {
				try {
					Socket s = server.accept();
					s.setTcpNoDelay(true);
					clients.add(s);
					// What it shows from the start, the game paused or not.
					if (last.length > 0) send(last);
				} catch (IOException e) {
					return;
				}
			}
		});
	}

	/** A frame was drawn since the last tick. */
	private static boolean drawn;

	/** Each frame drawn. */
	static void drawn(Minecraft mc) {
		drawn = true;
		frame(mc);
	}

	/** Each tick: with a mod that draws the world its own way, the frame's event may not come, and the ticks send the players instead. */
	static void ticked(Minecraft mc) {
		if (!drawn) frame(mc);
		drawn = false;
	}

	/** Where the players are and their pose, to Massif when it listens. */
	private static void frame(Minecraft mc) {
		if (clients.isEmpty() || mc.level == null || Bridge.current == null) return;
		float partial = mc.getDeltaTracker().getGameTimeDeltaPartialTick(true);
		StringBuilder out = new StringBuilder(16384).append("{\"dimension\":").append(new JsonPrimitive(mc.level.dimension().identifier().getPath())).append(",\"players\":[");
		boolean first = true;
		for (AbstractClientPlayer player : mc.level.players()) {
			if (!(mc.getEntityRenderDispatcher().getRenderer(player).createRenderState(player, partial) instanceof AvatarRenderState state) || state.isInvisible) continue;
			Identifier texture = player.getSkin().body().texturePath();
			String skin = texture.toString().replaceAll("[^a-z0-9._-]", "_");
			writeSkin(mc, Bridge.current.link.dir, texture, skin);
			out.append(first ? "" : ",").append("{\"id\":\"").append(player.getUUID()).append("\",\"name\":").append(new JsonPrimitive(player.getName().getString())).append(",\"skin\":\"").append(skin).append("\",\"at\":[").append(state.x).append(',').append(state.y).append(',').append(state.z).append("],\"quads\":[");
			first = false;
			quads(mc, state, player.getSkin().model() == PlayerModelType.SLIM, out);
			out.append("]}");
		}
		publish(out.append("]}\n").toString().getBytes(StandardCharsets.UTF_8));
	}

	/** Out of a world: no players. */
	static void gone() {
		if (!clients.isEmpty()) publish("{\"dimension\":\"\",\"players\":[]}\n".getBytes(StandardCharsets.UTF_8));
	}

	private static void publish(byte[] frame) {
		if (Arrays.equals(frame, last)) return;
		last = frame;
		send(frame);
	}

	private static void send(byte[] frame) {
		next.set(frame);
		LockSupport.unpark(writer);
	}

	/** The faces of the player's model, posed as {@code LivingEntityRenderer.submit} poses it. */
	private static void quads(Minecraft mc, AvatarRenderState state, boolean thin, StringBuilder out) {
		AvatarRenderer<?> renderer = (AvatarRenderer<?>) (Object) mc.getEntityRenderDispatcher().getRenderer(state);
		LivingEntityRendererAccess access = (LivingEntityRendererAccess) renderer;
		PoseStack pose = new PoseStack();
		pose.translate(renderer.getRenderOffset(state));
		if (state.hasPose(Pose.SLEEPING) && state.bedOrientation != null) {
			float f = state.eyeHeight - 0.1f;
			pose.translate(-state.bedOrientation.getStepX() * f, 0, -state.bedOrientation.getStepZ() * f);
		}
		pose.scale(state.scale, state.scale, state.scale);
		access.massif$setupRotations(state, pose, state.bodyRot, state.scale);
		pose.scale(-1, -1, 1);
		access.massif$scale(state, pose);
		pose.translate(0, -1.501f, 0);
		// Models of our own: posing the renderer's would pose what it is drawing.
		if (wide == null) {
			wide = new PlayerModel(mc.getEntityModels().bakeLayer(ModelLayers.PLAYER), false);
			slim = new PlayerModel(mc.getEntityModels().bakeLayer(ModelLayers.PLAYER_SLIM), true);
		}
		PlayerModel model = thin ? slim : wide;
		model.setupAnim(state);
		Vector3f p = new Vector3f();
		boolean[] first = {true};
		model.root().visit(pose, (at, path, index, cube) -> {
			if (!shown(model.root(), path)) return;
			for (ModelPart.Polygon polygon : cube.polygons) {
				for (ModelPart.Vertex v : polygon.vertices()) {
					at.pose().transformPosition(v.worldX(), v.worldY(), v.worldZ(), p);
					out.append(first[0] ? "" : ",");
					first[0] = false;
					number(out, p.x).append(',');
					number(out, p.y).append(',');
					number(out, p.z).append(',');
					number(out, v.u()).append(',');
					number(out, v.v());
				}
			}
		});
	}

	/** A part drawn: it and those it hangs from shown (a hat or a sleeve the player turned off is not). */
	private static boolean shown(ModelPart root, String path) {
		if (path.isEmpty()) return root.visible && !root.skipDraw;
		ModelPart part = root;
		for (String name : path.substring(1).split("/")) {
			part = part.getChild(name);
			if (!part.visible) return false;
		}
		return !part.skipDraw;
	}

	private static StringBuilder number(StringBuilder out, float v) {
		return out.append(Math.round(v * 2000) / 2000f);
	}

	/** The pixels of the skins downloaded: the game keeps them only on the graphics card. */
	private static final Map<Identifier, int[]> DOWNLOADED = new ConcurrentHashMap<>();

	public static void downloaded(Identifier texture, NativeImage image) {
		if (image.getWidth() == 64 && image.getHeight() == 64) DOWNLOADED.put(texture, image.getPixels());
	}

	/** The skin as the game has it, once: downloaded (made 64 by 64 already), or one of the game's own. */
	private static void writeSkin(Minecraft mc, Path dir, Identifier texture, String name) {
		if (!skins.add(name)) return;
		try {
			Path file = dir.resolve("skins").resolve(name + ".png"), tmp = file.resolveSibling(name + ".png.tmp");
			Files.createDirectories(file.getParent());
			int[] downloaded = DOWNLOADED.get(texture);
			if (downloaded != null) try (NativeImage image = new NativeImage(64, 64, false)) {
				for (int i = 0; i < downloaded.length; i++) image.setPixel(i % 64, i / 64, downloaded[i]);
				image.writeToFile(tmp);
			}
			else try (InputStream in = mc.getResourceManager().open(texture)) {
				Files.copy(in, tmp, StandardCopyOption.REPLACE_EXISTING);
			}
			Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
		} catch (IOException | RuntimeException e) {
			LOG.warn("Massif: the skin {} not written", texture, e);
		}
	}
}
