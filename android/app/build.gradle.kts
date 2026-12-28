import java.util.Properties

plugins {
    id("com.android.application")
}

/** Yayımlanan pakete giren işlemci mimarileri; sanal telefon için `-Pgedik.abis=x86_64` verilir. */
val phoneAbis = providers.gradleProperty("gedik.abis").getOrElse("arm64-v8a,armeabi-v7a").split(",")

/** İmza bilgileri depoda tutulmaz; dosyanın yeri `gedik.signing` özelliğiyle verilir. */
val signing = Properties().apply {
    providers.gradleProperty("gedik.signing").orNull?.let { file(it).inputStream().use(::load) }
}

android {
    namespace = "tr.com.yousefhut.gedik"
    compileSdk = 37

    defaultConfig {
        applicationId = "tr.com.yousefhut.gedik"
        minSdk = 29
        targetSdk = 37
        // Sürüm 1.2.3 için kod 10203 olur.
        versionCode = 105
        versionName = "0.1.5"
    }

    signingConfigs {
        if (!signing.isEmpty) {
            create("release") {
                storeFile = file(signing.getProperty("storeFile"))
                storePassword = signing.getProperty("storePassword")
                keyAlias = signing.getProperty("keyAlias")
                keyPassword = signing.getProperty("storePassword")
            }
        }
    }

    buildTypes {
        debug {
            ndk { abiFilters += "x86_64" }
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            ndk { abiFilters += phoneAbis }
            signingConfig = signingConfigs.findByName("release")
        }
    }

    // Kütüphaneler APK içinde sıkıştırılır; indirme küçülür.
    packaging {
        jniLibs { useLegacyPackaging = true }
        resources { excludes += listOf("kotlin/**", "META-INF/*.version", "DebugProbesKt.bin") }
    }
}

/** Rust çekirdeğini verilen mimariler için derler. */
fun registerCore(name: String, abis: List<String>) = tasks.register<Exec>(name) {
    workingDir = rootDir.parentFile
    val targets = abis.flatMap { listOf("-t", it) }
    val output = layout.projectDirectory.dir("src/main/jniLibs").asFile.path
    commandLine(
        listOf("cargo", "ndk") + targets + listOf("-P", "29", "-o", output) +
            listOf("build", "--locked", "--profile", "android", "-p", "gedik-android"),
    )
}

val coreForPhones = registerCore("buildCoreForPhones", phoneAbis)
val coreForEmulator = registerCore("buildCoreForEmulator", listOf("x86_64"))
tasks.configureEach {
    when (name) {
        "preReleaseBuild" -> dependsOn(coreForPhones)
        "preDebugBuild" -> dependsOn(coreForEmulator)
    }
}
