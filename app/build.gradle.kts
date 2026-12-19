import groovy.json.JsonSlurper
import java.io.ByteArrayOutputStream
import java.util.Properties
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.application)
}

// The game itself is the Rust crate at the repository root. This module wraps
// it in an APK: it builds the crate for each Android ABI with cargo-ndk and
// compiles miniquad's Java activity, which hands the surface and input events
// to Rust.

val appPackage = "ca.gibert.thornvale"
val rustLibName = "thornvale"
val ndkVersionPinned = "27.2.12479018"
val minSdkVersion = 26
val rustAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")

val localProperties = Properties().apply {
    val file = rootProject.file("local.properties")
    if (file.isFile) file.inputStream().use { load(it) }
}

fun versionCodeFor(versionName: String): Int {
    val match = Regex("""^(\d+)\.(\d+)\.(\d+)""").find(versionName)
        ?: throw GradleException(
            "appVersionName \"$versionName\" must start with major.minor.patch",
        )
    val (major, minor, patch) = match.destructured
    return major.toInt() * 1_000_000 + minor.toInt() * 1_000 + patch.toInt()
}

// Set by CI: the tag's version on tagged builds, the short commit SHA otherwise.
val suppliedVersionName = (
    providers.gradleProperty("appVersionName").orNull
        ?: providers.environmentVariable("APP_VERSION_NAME").orNull
)?.trim()?.removePrefix("v")?.ifEmpty { null }

val appVersionName = suppliedVersionName ?: "0.1.0"

val appVersionCode = (
    providers.gradleProperty("appVersionCode").orNull
        ?: providers.environmentVariable("APP_VERSION_CODE").orNull
)
    ?.toIntOrNull()
    ?: versionCodeFor(appVersionName)

// Optional Sentry DSN, compiled into the Rust library. Sentry stays off without one.
val sentryDsnValue = (
    providers.gradleProperty("sentryDsn").orNull
        ?: providers.environmentVariable("SENTRY_DSN").orNull
        ?: localProperties.getProperty("sentry.dsn")
        ?: ""
).trim()

val releaseKeystorePath = providers.environmentVariable("THORNVALE_KEYSTORE_FILE").orNull

/** Copies miniquad's Java activity into the build, filled in for this app. */
abstract class GenerateQuadJava : DefaultTask() {
    @get:InputFile
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val cargoLock: RegularFileProperty

    @get:Input
    abstract val packageName: Property<String>

    @get:Input
    abstract val libraryName: Property<String>

    @get:Internal
    abstract val crateDir: DirectoryProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @get:Inject
    abstract val execOps: ExecOperations

    @TaskAction
    fun generate() {
        val json = ByteArrayOutputStream()
        execOps.exec {
            workingDir = crateDir.get().asFile
            commandLine("cargo", "metadata", "--format-version", "1", "--locked")
            standardOutput = json
        }
        @Suppress("UNCHECKED_CAST")
        val packages = (JsonSlurper().parseText(json.toString()) as Map<String, Any>)["packages"]
            as List<Map<String, Any>>
        val miniquad = packages.firstOrNull { it["name"] == "miniquad" }
            ?: throw GradleException("miniquad is not a dependency of the crate")
        val javaDir = File(miniquad["manifest_path"] as String).parentFile.resolve("java")

        val out = outputDir.get().asFile
        out.deleteRecursively()
        // miniquad marks plugin insertion points with `//%` comments; with no
        // plugins they are simply dropped.
        fun fill(text: String) = text
            .replace("TARGET_PACKAGE_NAME", packageName.get())
            .replace("LIBRARY_NAME", libraryName.get())
            .lines()
            .filterNot { it.trim().startsWith("//%") }
            .joinToString("\n")

        val activityDir = out.resolve(packageName.get().replace('.', '/'))
        activityDir.mkdirs()
        activityDir.resolve("MainActivity.java")
            .writeText(fill(javaDir.resolve("MainActivity.java").readText()))
        val nativeDir = out.resolve("quad_native")
        nativeDir.mkdirs()
        nativeDir.resolve("QuadNative.java")
            .writeText(fill(javaDir.resolve("QuadNative.java").readText()))
    }
}

/** Builds the Rust library for every ABI with cargo-ndk. */
abstract class CargoNdkBuild : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Input
    abstract val abis: ListProperty<String>

    @get:Input
    abstract val platform: Property<Int>

    @get:Input
    abstract val libraryName: Property<String>

    @get:Input
    abstract val versionName: Property<String>

    @get:Input
    abstract val sentryDsn: Property<String>

    @get:Internal
    abstract val crateDir: DirectoryProperty

    @get:Internal
    abstract val ndkDir: DirectoryProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @get:Inject
    abstract val execOps: ExecOperations

    @TaskAction
    fun build() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        execOps.exec {
            workingDir = crateDir.get().asFile
            val args = mutableListOf("cargo", "ndk")
            abis.get().forEach { args += listOf("-t", it) }
            args += listOf(
                "--platform", platform.get().toString(),
                "-o", out.absolutePath,
                "build", "--release", "--lib", "--locked",
            )
            commandLine(args)
            if (System.getenv("ANDROID_NDK_HOME").isNullOrBlank()) {
                environment("ANDROID_NDK_HOME", ndkDir.get().asFile.absolutePath)
            }
            environment("APP_VERSION_NAME", versionName.get())
            environment("SENTRY_DSN", sentryDsn.get())
        }
        // cargo-ndk also copies dependencies' own dynamic libraries, which
        // the game does not load.
        val keep = "lib${libraryName.get()}.so"
        out.walkTopDown()
            .filter { it.isFile && it.name.endsWith(".so") && it.name != keep }
            .forEach { it.delete() }
    }
}

val crateRoot = rootProject.layout.projectDirectory

val generateQuadJava = tasks.register<GenerateQuadJava>("generateQuadJava") {
    cargoLock.set(crateRoot.file("Cargo.lock"))
    packageName.set(appPackage)
    libraryName.set(rustLibName)
    crateDir.set(crateRoot)
    outputDir.set(layout.buildDirectory.dir("generated/quadJava"))
}

val cargoNdkBuild = tasks.register<CargoNdkBuild>("cargoNdkBuild") {
    sources.from(
        crateRoot.file("Cargo.toml"),
        crateRoot.file("Cargo.lock"),
        crateRoot.dir("src"),
    )
    abis.set(rustAbis)
    platform.set(minSdkVersion)
    libraryName.set(rustLibName)
    versionName.set(appVersionName)
    sentryDsn.set(sentryDsnValue)
    crateDir.set(crateRoot)
    ndkDir.set(
        androidComponents.sdkComponents.sdkDirectory.map { it.dir("ndk/$ndkVersionPinned") },
    )
    outputDir.set(layout.buildDirectory.dir("rustJniLibs"))
}

android {
    namespace = appPackage
    compileSdk = 35
    ndkVersion = ndkVersionPinned

    defaultConfig {
        applicationId = appPackage
        minSdk = minSdkVersion
        targetSdk = 35
        versionCode = appVersionCode
        versionName = appVersionName
    }

    signingConfigs {
        // Release signing is optional. CI supplies these environment variables
        // from repository secrets; without them the release APK is unsigned.
        if (!releaseKeystorePath.isNullOrBlank()) {
            create("release") {
                storeFile = file(releaseKeystorePath)
                storePassword = providers.environmentVariable("THORNVALE_KEYSTORE_PASSWORD").orNull
                keyAlias = providers.environmentVariable("THORNVALE_KEY_ALIAS").orNull
                keyPassword = providers.environmentVariable("THORNVALE_KEY_PASSWORD").orNull
            }
        }
    }

    buildTypes {
        release {
            // The Java side is two small classes called from native code by
            // name, so there is nothing worth shrinking.
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        abortOnError = true
        // The activity comes from miniquad unchanged; its findings are upstream's.
        lintConfig = file("lint.xml")
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.java?.addGeneratedSourceDirectory(generateQuadJava, GenerateQuadJava::outputDir)
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoNdkBuild, CargoNdkBuild::outputDir)
    }
}
