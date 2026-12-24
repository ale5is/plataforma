package dev.horizonlab.parity;

import com.mojang.brigadier.tree.ArgumentCommandNode;
import com.mojang.brigadier.tree.CommandNode;
import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.commands.CommandBuildContext;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.flag.FeatureFlags;
import com.mojang.brigadier.CommandDispatcher;
import net.minecraft.commands.suggestions.SuggestionProviders;

/**
 * Lists the argument nodes of vanilla's full command tree (Commands with
 * CommandSelection.ALL, the tree the commands report shows) that carry a
 * custom suggestion provider, with the provider's network name
 * (SuggestionProviders.getName: ask_server unless it is one of the named
 * client-side providers). ClientboundCommandsPacket sends that name; the
 * report does not include it. One line per node: the path of node names
 * from the root, space separated, a tab, the provider id.
 */
public final class VanillaCommandSuggestionsExporter {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        CommandBuildContext context = CommandBuildContext.simple(FeatureFlags.VANILLA_SET);
        CommandDispatcher<CommandSourceStack> dispatcher = new CommandDispatcher<>();
        Commands.registerVanillaCommands(dispatcher, Commands.CommandSelection.ALL, context);
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(Path.of(args[0])))) {
            walk(dispatcher.getRoot(), "", out);
        }
    }

    static void walk(CommandNode<CommandSourceStack> node, String path, PrintWriter out) {
        for (CommandNode<CommandSourceStack> child : node.getChildren()) {
            String childPath = path.isEmpty() ? child.getName() : path + " " + child.getName();
            if (child instanceof ArgumentCommandNode<CommandSourceStack, ?> arg && arg.getCustomSuggestions() != null) {
                out.println(childPath + "\t" + SuggestionProviders.getName(arg.getCustomSuggestions()));
            }
            walk(child, childPath, out);
        }
    }
}
