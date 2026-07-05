# Notes — cargo-ndk JNI bridging & fd ownership (Android)

Implementation notes for wiring `cc-platform-android` to `CcVpnService` in a
later phase. Phase 1 ships only stubs; this records the intended mechanics.

## Building the native library with cargo-ndk

`cc-platform-android` is a standalone crate (not in the `rust/` workspace) built
as a `cdylib` for each Android ABI:

```
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk

cargo ndk \
  -t arm64-v8a -t armeabi-v7a -t x86_64 \
  -o ../../app/android/app/src/main/jniLibs \
  build --release
```

This emits `libcc_platform_android.so` per ABI into the app's `jniLibs/`, where
Gradle packages them into the APK. The library is loaded on-device via
`System.loadLibrary("cc_platform_android")` (or through
`flutter_rust_bridge`'s loader).

## JNI bridge shape

The core is linked in-process through `flutter_rust_bridge`. The
platform-adapter calls that must reach Android APIs (`VpnService.establish`,
`VpnService.protect`, `ConnectivityManager`) cannot be done from pure Rust —
they need a JVM reference. Plan:

1. On service start, `CcVpnService` (Kotlin) registers itself with the native
   layer, passing a JNI `GlobalRef` (or the `JavaVM*` + cached method IDs) into
   Rust, e.g. `nativeAttachVpnService(this)`.
2. `AndroidPlatform` stores that reference. Its async methods then:
   - `open_tun`  -> call up into `CcVpnService.establishTun()`, receive the
     detached fd, return it as `TunHandle.raw`.
   - `protect_socket(fd)` -> call `CcVpnService.protectSocket((int) fd)`.
   - `close_tun` -> call back to close the fd / `stopSelf()`.
   - `network_state` -> query `ConnectivityManager` through JNI.
3. All JNI attach/detach must happen on threads attached to the JVM
   (`AttachCurrentThread` / `DetachCurrentThread`); async executor threads are
   not attached by default.

## File descriptor ownership (critical)

- `VpnService.Builder.establish()` returns a `ParcelFileDescriptor` that **owns**
  the TUN fd.
- `ParcelFileDescriptor.detachFd()` transfers ownership OUT of the PFD to native
  code. After `detachFd()`, the JVM will NOT close the fd — the Rust core must.
- The core holds the fd for the lifetime of the tunnel and releases it via
  `PlatformAdapter::close_tun`, which closes the raw fd (and tells the service to
  `stopSelf()`).
- `CcVpnService` keeps the PFD only as a Phase-1 safety net in `onDestroy`; once
  the fd is detached and handed off, that field is effectively stale and closing
  it must be avoided (double-close). The real impl should null it after detach.
- `fd` values cross the boundary as `i64` in Rust (`TunHandle.raw`, the
  `protect_socket` arg) but are `int` in the Android API — cast carefully
  (`(int) fd`) and validate the range.
