plugins {
	id("net.fabricmc.fabric-loom")
}

val minecraft = sc.current.version
version = "${property("mod_version")}+$minecraft"
group = property("maven_group") as String
base.archivesName = "massif-fabric"

sc.constants.match("fabric", "fabric", "neoforge", "forge")

repositories {
	mavenCentral()
}

// The game test is written against 26.3's screens.
if (minecraft == "26.3") fabricApi {
	// src/gametest: drives a real client (a world made, G pressed, sends of Massif written into it, undone, previewed).
	configureTests {
		createSourceSet = true
		modId = "massif-gametest"
		enableGameTests = false
		enableClientGameTests = true
		eula = true
	}
}

// G opens Massif as built in this repository (tools/task.sh cargo build -p massif-app); not in the game test,
// which writes Massif's sends itself.
tasks.named<JavaExec>("runClient") {
	val exe = if (System.getProperty("os.name").lowercase().contains("win")) ".exe" else ""
	environment("MASSIF_EXE", rootProject.file("../target/debug/massif$exe").absolutePath)
}

sourceSets.main {
	java.exclude("massif/mod/NeoForge*.java", "massif/mod/Forge*.java", "massif/mod/mixin/Forge*.java")
}

dependencies {
	"minecraft"("com.mojang:minecraft:$minecraft")
	implementation("net.fabricmc:fabric-loader:${property("loader_version")}")
	implementation("net.fabricmc.fabric-api:fabric-api:${property("fabric_api_version")}")

	testImplementation("org.junit.jupiter:junit-jupiter:5.11.4")
	testRuntimeOnly("org.junit.platform:junit-platform-launcher")

	// -PextraMods=<folder>: the game and its tests run with the mods' jars in it too (ScalableLux, C2ME…).
	findProperty("extraMods")?.let { runtimeOnly(fileTree(it) { include("*.jar") }) }
}

tasks.test {
	useJUnitPlatform()
}

tasks.processResources {
	exclude("META-INF/neoforge.mods.toml", "META-INF/mods.toml", "massif.forge.mixins.json", "pack.mcmeta")
	val version = project.version
	inputs.property("version", version)
	val minecraftVersion = sc.current.version
	inputs.property("minecraft", minecraftVersion)
	filesMatching("fabric.mod.json") {
		expand("version" to version, "minecraft" to minecraftVersion)
	}
}

tasks.withType<JavaCompile>().configureEach {
	options.encoding = "UTF-8"
	options.release = 25
}

java {
	sourceCompatibility = JavaVersion.VERSION_25
	targetCompatibility = JavaVersion.VERSION_25
}

// Loom sets a run's folder itself: -Pselftest's are told here (see selftest.gradle).
if (project.hasProperty("selftest")) loom {
	runs {
		named("client") { runDir = "run-selftest-client" }
		named("server") { runDir = "run-selftest" }
	}
}
apply(from = rootProject.file("selftest.gradle"))
