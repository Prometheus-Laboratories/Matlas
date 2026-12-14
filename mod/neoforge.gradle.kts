plugins {
	id("net.neoforged.moddev")
}

val minecraft = sc.current.version
version = "${property("mod_version")}+$minecraft"
group = property("maven_group") as String
base.archivesName = "massif-neoforge"

sc.constants.match("neoforge", "fabric", "neoforge", "forge")

repositories {
	mavenCentral()
}

java.toolchain.languageVersion = JavaLanguageVersion.of(25)

// The other loaders' entry points, metadata and tests stay out.
sourceSets.main {
	java.exclude("massif/mod/Fabric*.java")
	resources.exclude("fabric.mod.json")
}
sourceSets.test {
	java.setSrcDirs(emptyList<String>())
}

neoForge {
	version = property("neo_version") as String
	runs {
		register("client") { client() }
		register("server") {
			server()
			programArgument("--nogui")
		}
		// A server that tries the mod's server side by itself (see SelfTest), in a world made anew.
		register("selftestClient") {
			client()
			systemProperty("massif.selftest", "true")
			gameDirectory = layout.projectDirectory.dir("run-selftest-client")
		}
		register("selftest") {
			server()
			programArgument("--nogui")
			systemProperty("massif.selftest", "true")
			gameDirectory = layout.projectDirectory.dir("run-selftest")
		}
	}
	mods {
		register("massif") { sourceSet(sourceSets.main.get()) }
	}
}

tasks.named<JavaExec>("runSelftest") {
	val dir = layout.projectDirectory.dir("run-selftest").asFile
	doFirst { freshServer(dir) }
}

tasks.processResources {
	val version = project.version
	inputs.property("version", version)
	inputs.property("minecraft", minecraft)
	filesMatching("META-INF/neoforge.mods.toml") {
		expand("version" to version, "minecraft" to minecraft)
	}
}

tasks.withType<JavaCompile>().configureEach {
	options.encoding = "UTF-8"
}

fun freshServer(dir: File) {
	dir.resolve("world").deleteRecursively()
	dir.mkdirs()
	dir.resolve("eula.txt").writeText("eula=true\n")
	dir.resolve("server.properties").writeText("level-type=minecraft\\:flat\nonline-mode=false\nserver-port=0\npause-when-empty-seconds=-1\n")
}
