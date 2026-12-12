-- Remaining time of a running focus-time session, read from its control socket.
return {
    title = "Focus time",
    icon = "timer",
    views = { "bar" },
    capabilities = {
        provider = true,
    },
    provider = {
        command = { "provider.pl" },
    },
}
