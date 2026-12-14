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

fabricApi {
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
	java.exclude("massif/mod/NeoForge*.java", "massif/mod/Forge*.java")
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
	exclude("META-INF/neoforge.mods.toml")
	val version = project.version
	inputs.property("version", version)
	filesMatching("fabric.mod.json") {
		expand("version" to version)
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

// runSelftest: a server that tries the mod's server side by itself (see SelfTest), in a world made anew.
loom {
	runs {
		register("selftestClient") {
			client()
			property("massif.selftest", "true")
			runDir = "run-selftest-client"
		}
		register("selftest") {
			server()
			property("massif.selftest", "true")
			runDir = "run-selftest"
		}
	}
}
tasks.named<JavaExec>("runSelftest") {
	val dir = layout.projectDirectory.dir("run-selftest").asFile
	doFirst {
		dir.resolve("world").deleteRecursively()
		dir.mkdirs()
		dir.resolve("eula.txt").writeText("eula=true\n")
		dir.resolve("server.properties").writeText("level-type=minecraft\\:flat\nonline-mode=false\nserver-port=0\npause-when-empty-seconds=-1\n")
	}
}
