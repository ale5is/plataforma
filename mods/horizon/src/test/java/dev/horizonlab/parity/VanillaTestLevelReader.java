package dev.horizonlab.parity;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Proxy;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.LevelReader;

/** Minimal reader for registry-backed block sound sets; no world or chunk is created. */
final class VanillaTestLevelReader {
    static final LevelReader INSTANCE = create();

    private VanillaTestLevelReader() {}

    static LevelReader create() {
        RegistryAccess access = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        return (LevelReader) Proxy.newProxyInstance(
            LevelReader.class.getClassLoader(),
            new Class<?>[] {LevelReader.class},
            (proxy, method, args) -> {
                if (method.getName().equals("registryAccess")) return access;
                if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
                throw new UnsupportedOperationException("Unexpected sound-reader query: " + method);
            }
        );
    }
}
