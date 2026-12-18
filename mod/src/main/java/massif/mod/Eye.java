package massif.mod;

import net.minecraft.client.renderer.SubmitNodeCollector;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.core.SectionPos;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.gizmos.TextGizmo;
import net.minecraft.resources.Identifier;
import net.minecraft.util.LightCoordsUtil;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.phys.Vec3;
import org.joml.Vector3fc;

/**
 * Massif's eye in the game: a ball where Massif looks from, named after the player, its face turned to what
 * it looks at, an arrow to the block under Massif's pointer, and, for its 2D map, the outline of what the map shows
 * laid over the land, with the lines from the eye to its corners. Told where to be each tick, drawn each frame so
 * that nothing trails a moving camera. The ball is solid like a mob: blocks, water and clouds in front hide it. Its
 * name, and the dot it becomes far off, show through everything.
 */
final class Eye {
	private static final Identifier WHITE = Identifier.fromNamespaceAndPath("massif", "textures/white.png");
	private static final int SEGMENTS = 16, STACKS = 24, SLICES = 48;
	/** The ball's radius, and the distance past which it shows as a dot instead. */
	private static final double R = 6.8, FAR = 512, SCREEN = 64;
	private Link.View view;
	private String name;
	private int color;
	private Vec3 eye, look, middle;
	private long drawn;

	/** A facet, its corners from the camera. */
	private record Quad(Vec3 a, Vec3 b, Vec3 c, Vec3 d, int color) {}

	void set(Link.View view, String name, int color) {
		this.view = view;
		this.name = name;
		this.color = color;
		if (view == null) eye = look = middle = null;
	}

	void draw(Minecraft mc, Vec3 cam, PoseStack pose, SubmitNodeCollector nodes) {
		if (view == null || mc.level == null) return;
		// Glides half the way in a twentieth of a second, however fast the frames come.
		long now = System.nanoTime();
		double step = 1 - Math.pow(0.5, (now - drawn) / 50e6);
		drawn = now;
		Vec3 e = at(view.eye()), t = at(view.target());
		eye = eye == null ? e : eye.lerp(e, step);
		look = look == null ? t : look.lerp(t, step);
		if (view.center() == null) middle = null;
		else middle = middle == null ? at(view.center()) : middle.lerp(at(view.center()), step);

		double away = cam.distanceTo(eye);
		boolean afar = away > FAR;
		// In the player's colour, which outlines their changes for everyone.
		int line = 0xE0000000 | color;
		// Its face turns to what it looks at.
		Vec3 ahead = look.subtract(eye);
		ahead = ahead.lengthSqr() > 1e-6 ? ahead.normalize() : new Vec3(0, 0, 1);
		Vec3 side = ahead.cross(new Vec3(0, 1, 0));
		side = side.lengthSqr() < 1e-6 ? new Vec3(1, 0, 0) : side.normalize();
		Vec3 up = side.cross(ahead);
		// Far off, a dot drawn as if at SCREEN towards it, never past what the game draws.
		Vec3 shown = afar ? cam.add(eye.subtract(cam).normalize().scale(SCREEN)) : eye;
		if (afar) Gizmos.point(shown, 0xFF000000 | color, 14).setAlwaysOnTop();
		else {
			List<Quad> quads = new ArrayList<>();
			ball(quads, cam, color, side, up, ahead);
			face(quads, cam, side, up, ahead);
			submit(pose, nodes, quads);
		}
		ring(mc.level, line);
		// Where it looks.
		if (look.distanceTo(eye) > R * 1.05) {
			Gizmos.arrow(eye.add(ahead.scale(R * 1.05)), look, line, 2);
			Gizmos.circle(look.add(0, 0.05, 0), 1.5f, GizmoStyle.strokeAndFill(line, 2, 0x40000000 | color));
		}
		label(mc, cam, shown, afar);
		if (middle != null && !afar) sight(0x90000000 | color);
		if (view.area() != null && view.area().length == 4) area(mc.level, view.area(), 0x90000000 | color);
	}

	/** The name, one size on the screen however far, larger under the player's crosshair, a shadow behind it. */
	private void label(Minecraft mc, Vec3 cam, Vec3 shown, boolean afar) {
		var camera = mc.gameRenderer.mainCamera();
		Vector3fc f = camera.forwardVector(), u = camera.upVector();
		Vec3 forward = new Vec3(f.x(), f.y(), f.z()), top = new Vec3(u.x(), u.y(), u.z());
		Vec3 to = shown.subtract(cam);
		boolean aimed = Math.acos(Math.clamp(forward.dot(to.normalize()), -1, 1)) < Math.atan((afar ? 1 : R) / to.length()) + 0.02;
		double above = afar ? 1.5 : R + 0.6;
		float scale = (float) (0.05 * cam.distanceTo(shown.add(0, above, 0))) * (aimed ? 1.5f : 1);
		Vec3 where = shown.add(0, above + scale * 0.4, 0);
		// A font pixel right and down, and a little farther, so that it stays behind.
		Vec3 behind = where.add(forward.cross(top).subtract(top).scale(scale / 16)).add(forward.scale(scale * 0.05));
		Gizmos.billboardText(name, behind, TextGizmo.Style.forColorAndCentered(0xFF101010).withScale(scale)).setAlwaysOnTop();
		Gizmos.billboardText(name, where, TextGizmo.Style.forColorAndCentered(aimed ? 0xFFFFFF55 : 0xFFFFFFFF).withScale(scale)).setAlwaysOnTop();
	}

	/** A ring laid on the ground below it, and a line down to it; none where the land is not loaded, or over the void. */
	private void ring(ClientLevel level, int line) {
		Vec3 prev = null;
		for (int k = 0; k <= SLICES; k++) {
			double a = k * 2 * Math.PI / SLICES, x = eye.x + R * Math.cos(a), z = eye.z + R * Math.sin(a);
			double y = ground(level, x, z, Double.NaN);
			Vec3 q = Double.isNaN(y) ? null : new Vec3(x, y + 0.1, z);
			if (prev != null && q != null) Gizmos.line(prev, q, line, 3);
			prev = q;
		}
		double y = ground(level, eye.x, eye.z, Double.NaN);
		if (y < eye.y - R) Gizmos.line(eye.add(0, -R, 0), new Vec3(eye.x, y + 0.05, eye.z), 0x80000000 | color, 1.5f);
	}

	/** What a 3D view sees: the pyramid from the eye towards the view's middle, open as Massif's camera. */
	private void sight(int color) {
		Vec3 axis = middle.subtract(eye);
		double length = axis.length();
		if (length < 1e-3) return;
		Vec3 ahead = axis.scale(1 / length), side = ahead.cross(new Vec3(0, 1, 0));
		side = side.lengthSqr() < 1e-6 ? new Vec3(1, 0, 0) : side.normalize();
		Vec3 up = side.cross(ahead);
		// Massif's camera: 70 degrees walking (its middle within 2 blocks), else 50.
		// shortcut: the view's shape is taken for 16:9; send it from Massif if that misleads.
		double depth = Math.clamp(length, 8, 48), h = Math.tan(Math.toRadians(length < 2 ? 70 : 50) / 2) * depth, w = h * 16 / 9;
		Vec3 mid = eye.add(ahead.scale(depth)), right = side.scale(w), top = up.scale(h);
		Vec3[] c = {mid.add(right).add(top), mid.subtract(right).add(top), mid.subtract(right).subtract(top), mid.add(right).subtract(top)};
		for (int k = 0; k < 4; k++) {
			Gizmos.line(eye, c[k], color, 1.5f);
			Gizmos.line(c[k], c[(k + 1) % 4], color, 1.5f);
		}
	}

	/** A solid ball, lit from above, its facets lined up with the face. */
	private void ball(List<Quad> quads, Vec3 cam, int color, Vec3 side, Vec3 up, Vec3 ahead) {
		Vec3 light = new Vec3(0.3, 0.9, 0.3).normalize();
		Vec3[][] p = new Vec3[STACKS + 1][SLICES + 1];
		for (int i = 0; i <= STACKS; i++) {
			double lat = -Math.PI / 2 + i * Math.PI / STACKS;
			for (int j = 0; j <= SLICES; j++) {
				double lon = j * 2 * Math.PI / SLICES;
				p[i][j] = side.scale(Math.cos(lat) * Math.cos(lon)).add(up.scale(Math.sin(lat))).add(ahead.scale(Math.cos(lat) * Math.sin(lon)));
			}
		}
		for (int i = 0; i < STACKS; i++) {
			for (int j = 0; j < SLICES; j++) {
				Vec3 n = p[i][j].add(p[i + 1][j + 1]).normalize();
				quad(quads, cam, R, p[i][j], p[i][j + 1], p[i + 1][j + 1], p[i + 1][j], shade(color, 0.6 + 0.4 * Math.max(0, n.dot(light))));
			}
		}
	}

	/** Two eyes with their pupils and a glint, and a smile, lying on the side of the ball that looks ahead. */
	private void face(List<Quad> quads, Vec3 cam, Vec3 side, Vec3 up, Vec3 ahead) {
		for (int k = -1; k <= 1; k += 2) {
			disc(quads, cam, R * 1.02, side, up, ahead, k * 0.36, 0.18, 0.23, 0xFFFFFFFF);
			disc(quads, cam, R * 1.03, side, up, ahead, k * 0.33, 0.17, 0.12, 0xFF151515);
			disc(quads, cam, R * 1.04, side, up, ahead, k * 0.33 + 0.04, 0.22, 0.038, 0xFFFFFFFF);
		}
		for (int k = -5; k < 5; k++) {
			double u = k * 0.05, v = (k + 1) * 0.05, yu = u * u * 2.2 - 0.34, yv = v * v * 2.2 - 0.34;
			quad(quads, cam, R * 1.02, onFace(side, up, ahead, u, yu - 0.018), onFace(side, up, ahead, v, yv - 0.018),
				onFace(side, up, ahead, v, yv + 0.018), onFace(side, up, ahead, u, yu + 0.018), 0xFF151515);
		}
	}

	/** The direction from the middle to the point {@code (x, y)} off the middle of the face. */
	private static Vec3 onFace(Vec3 side, Vec3 up, Vec3 ahead, double x, double y) {
		return ahead.add(side.scale(x)).add(up.scale(y)).normalize();
	}

	/** A round patch on the ball, {@code (x, y)} off the middle of the face. */
	private void disc(List<Quad> quads, Vec3 cam, double r, Vec3 side, Vec3 up, Vec3 ahead, double x, double y, double size, int fill) {
		Vec3 mid = onFace(side, up, ahead, x, y), prev = null;
		for (int k = 0; k <= SLICES; k++) {
			double a = k * 2 * Math.PI / SLICES;
			Vec3 rim = onFace(side, up, ahead, x + size * Math.cos(a), y + size * Math.sin(a));
			if (prev != null) quad(quads, cam, r, mid, prev, rim, rim, fill);
			prev = rim;
		}
	}

	/** A facet, its corners as directions from the middle, wound to face outwards: the far side is not drawn. */
	private void quad(List<Quad> quads, Vec3 cam, double r, Vec3 a, Vec3 b, Vec3 c, Vec3 d, int fill) {
		if (c.subtract(a).cross(d.subtract(b)).dot(a.add(c)) < 0) {
			Vec3 swap = b;
			b = d;
			d = swap;
		}
		Vec3 from = eye.subtract(cam);
		quads.add(new Quad(from.add(a.scale(r)), from.add(b.scale(r)), from.add(c.scale(r)), from.add(d.scale(r)), fill));
	}

	/** Drawn as mobs are, so that it is hidden by what stands before it and hides what is behind. */
	private static void submit(PoseStack pose, SubmitNodeCollector nodes, List<Quad> quads) {
		nodes.submitCustomGeometry(pose, RenderTypes.entitySolid(WHITE), (at, out) -> {
			for (Quad q : quads) {
				vertex(at, out, q.a(), q.color());
				vertex(at, out, q.b(), q.color());
				vertex(at, out, q.c(), q.color());
				vertex(at, out, q.d(), q.color());
			}
		});
	}

	/** Full bright, its normal up: the colour as given, the shading being in it. */
	private static void vertex(PoseStack.Pose pose, VertexConsumer out, Vec3 p, int color) {
		out.addVertex(pose, (float) p.x, (float) p.y, (float) p.z).setColor(color).setUv(0, 0).setOverlay(OverlayTexture.NO_OVERLAY).setLight(LightCoordsUtil.FULL_BRIGHT).setNormal(pose, 0, 1, 0);
	}

	private static int shade(int color, double by) {
		return 0xFF000000 | (int) ((color >> 16 & 255) * by) << 16 | (int) ((color >> 8 & 255) * by) << 8 | (int) ((color & 255) * by);
	}

	/** What Massif's 2D map shows: its outline over the land, and the lines from the eye to its corners. */
	private void area(ClientLevel level, double[] a, int color) {
		double[][] corners = {{a[0], a[1]}, {a[2], a[1]}, {a[2], a[3]}, {a[0], a[3]}};
		double y = look.y;
		for (int c = 0; c < 4; c++) {
			double[] from = corners[c], to = corners[(c + 1) % 4];
			Vec3 prev = null;
			for (int k = 0; k <= SEGMENTS; k++) {
				double x = from[0] + (to[0] - from[0]) * k / SEGMENTS, z = from[1] + (to[1] - from[1]) * k / SEGMENTS;
				y = ground(level, x, z, y);
				Vec3 q = new Vec3(x, y + 0.1, z);
				// The outline is a map mark, over the land even where it dips into it.
				if (prev != null) Gizmos.line(prev, q, color, 2).setAlwaysOnTop();
				else Gizmos.line(eye, q, 0x50000000 | (color & 0xFFFFFF), 1);
				prev = q;
			}
		}
	}

	/** The top of the land at a point, or {@code or} where its chunk is not loaded or holds none. */
	private static double ground(ClientLevel level, double x, double z, double or) {
		int bx = (int) Math.floor(x), bz = (int) Math.floor(z);
		// Not hasChunk: the client's level says yes to every chunk.
		if (level.getChunkSource().getChunk(SectionPos.blockToSectionCoord(bx), SectionPos.blockToSectionCoord(bz), ChunkStatus.FULL, false) == null) return or;
		int y = level.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, bx, bz);
		return y <= level.getMinY() ? or : y;
	}

	private static Vec3 at(double[] p) {
		return new Vec3(p[0], p[1], p[2]);
	}
}
