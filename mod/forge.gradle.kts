plugins {
	java
	id("net.minecraftforge.gradle")
}

val minecraftVersion = sc.current.version
version = "${property("mod_version")}+$minecraftVersion"
group = property("maven_group") as String
base.archivesName = "massif-forge"

sc.constants.match("forge", "fabric", "neoforge", "forge")

java.toolchain.languageVersion = JavaLanguageVersion.of(25)

// The other loaders' entry points, metadata and tests stay out.
sourceSets.main {
	java.exclude("massif/mod/Fabric*.java", "massif/mod/NeoForge*.java")
	resources.exclude("fabric.mod.json", "META-INF/neoforge.mods.toml")
}
sourceSets.test {
	java.setSrcDirs(emptyList<String>())
}

minecraft {
	runs {
		configureEach {
			args("--mixin.config=massif.mixins.json", "--mixin.config=massif.forge.mixins.json")
		}
		// ForgeGradle sets the folder and the properties itself: -Pselftest is told here too (see selftest.gradle).
		val selftest = project.hasProperty("selftest")
		register("client") {
			workingDir = layout.projectDirectory.dir(if (selftest) "run-selftest-client" else "run")
			if (selftest) systemProperty("massif.selftest", "true")
		}
		register("server") {
			workingDir = layout.projectDirectory.dir(if (selftest) "run-selftest" else "run")
			if (selftest) systemProperty("massif.selftest", "true")
			args("--nogui")
		}
	}
}

repositories {
	minecraft.mavenizer(this)
	maven(fg.forgeMaven)
	maven(fg.minecraftLibsMaven)
	mavenCentral()
}

dependencies {
	implementation(minecraft.dependency("net.minecraftforge:forge:$minecraftVersion-${property("forge_version")}"))
	annotationProcessor("net.minecraftforge:eventbus-validator:7.0.6")
}

tasks.processResources {
	val version = project.version
	inputs.property("version", version)
	inputs.property("minecraft", minecraftVersion)
	val packFormat = project.property("pack_format") as String
	inputs.property("pack_format", packFormat)
	filesMatching("pack.mcmeta") {
		expand("pack_format" to packFormat)
	}
	filesMatching("META-INF/mods.toml") {
		expand("version" to version, "minecraft" to minecraftVersion)
	}
}

tasks.jar {
	manifest.attributes("MixinConfigs" to "massif.mixins.json,massif.forge.mixins.json")
}

tasks.withType<JavaCompile>().configureEach {
	options.encoding = "UTF-8"
}

apply(from = rootProject.file("selftest.gradle"))
