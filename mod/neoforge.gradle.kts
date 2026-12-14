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
	java.exclude("massif/mod/Fabric*.java", "massif/mod/Forge*.java", "massif/mod/mixin/Forge*.java")
	resources.exclude("fabric.mod.json", "META-INF/mods.toml", "massif.forge.mixins.json", "pack.mcmeta")
}
sourceSets.test {
	java.setSrcDirs(emptyList<String>())
}

neoForge {
	version = property("neo_version") as String
	runs {
		// ModDevGradle sets a run's folder itself: -Pselftest's are told here (see selftest.gradle).
		val selftest = project.hasProperty("selftest")
		register("client") {
			client()
			if (selftest) gameDirectory = layout.projectDirectory.dir("run-selftest-client")
		}
		register("server") {
			server()
			if (selftest) gameDirectory = layout.projectDirectory.dir("run-selftest")
			programArgument("--nogui")
		}
	}
	mods {
		register("massif") { sourceSet(sourceSets.main.get()) }
	}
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

apply(from = rootProject.file("selftest.gradle"))
