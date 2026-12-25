package dev.horizonlab.parity;

import com.mojang.serialization.Codec;
import net.minecraft.core.Holder;
import net.minecraft.core.IdMapper;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.chunk.PalettedContainer;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.Strategy;

/** Builds the 26.4.1 chunk palette codecs around the exact fixture biome ids. */
final class VanillaPalettedContainerFactory {
    private VanillaPalettedContainerFactory() {}

    static PalettedContainerFactory create(IdMapper<Holder<Biome>> ids, Holder<Biome> defaultBiome) {
        return create(ids, defaultBiome, Blocks.AIR.defaultBlockState());
    }

    static PalettedContainerFactory create(
        IdMapper<Holder<Biome>> ids,
        Holder<Biome> defaultBiome,
        BlockState defaultBlock
    ) {
        Strategy<BlockState> blocks = Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY);
        Strategy<Holder<Biome>> noiseBiomes = Strategy.createForNoiseBiomes(ids);
        Strategy<Holder<Biome>> biomes = Strategy.createForBiomes(ids);
        Codec<Holder<Biome>> holderCodec = Codec.INT.xmap(ids::byId, ids::getId);
        return new PalettedContainerFactory(
            blocks,
            defaultBlock,
            PalettedContainer.codecRW(BlockState.CODEC, blocks, defaultBlock),
            defaultBiome,
            noiseBiomes,
            PalettedContainer.codecRO(holderCodec, noiseBiomes, defaultBiome),
            biomes,
            PalettedContainer.codecRO(holderCodec, biomes, defaultBiome)
        );
    }
}
