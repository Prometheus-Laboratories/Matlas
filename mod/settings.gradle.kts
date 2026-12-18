pluginManagement {
	repositories {
		maven("https://maven.fabricmc.net/") { name = "Fabric" }
		maven("https://maven.kikugie.dev/releases") { name = "KikuGie" }
		maven("https://maven.neoforged.net/releases") { name = "NeoForged" }
		maven("https://maven.minecraftforge.net/") { name = "MinecraftForge" }
		mavenCentral()
		gradlePluginPortal()
	}
}

plugins {
	id("net.fabricmc.fabric-loom") version "1.19.7" apply false
	id("net.neoforged.moddev") version "2.0.150" apply false
	id("net.minecraftforge.gradle") version "[7.0.17,8)" apply false
	id("dev.kikugie.stonecutter") version "0.10.1"
	id("org.gradle.toolchains.foojay-resolver-convention") version "1.0.0"
}

stonecutter {
	// One node per Minecraft version and loader, named <version>-<loader>, all built from src/.
	create(rootProject) {
		version("26.3-fabric", "26.3").buildscript("fabric.gradle.kts")
		version("26.3-neoforge", "26.3").buildscript("neoforge.gradle.kts")
		version("26.3-forge", "26.3").buildscript("forge.gradle.kts")
		vcsVersion = "26.3-fabric"
	}
}

rootProject.name = "massif"
