plugins { id("com.android.application") version "9.0.0" }

android {
    namespace = "dev.sidepixel"
    compileSdk = 36
    defaultConfig {
        applicationId = "dev.sidepixel"
        minSdk = 26
        targetSdk = 36
        versionCode = 3
        versionName = "0.3"
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
    implementation("androidx.activity:activity:1.10.1")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
}
