-- Bar button for focus-time: the remaining time while a session runs, dimmed while
-- paused. A click toggles the pause.

local look = require("../lib/look")

local function clock(secs: number): string
    local h, m, s = secs // 3600, secs // 60 % 60, secs % 60
    if h > 0 then
        return string.format("%d:%02d:%02d", h, m, s)
    end
    return string.format("%02d:%02d", m, s)
end

return {
    views = {
        bar = function(ctx: Context)
            local provider = assert(ctx.instance).provider
            local status = provider.state.status
            -- Show problems such as a missing approval; stay empty without a session.
            if provider.status ~= "running" and provider.status ~= "starting" then
                return look.text{ text = "focus: " .. provider.status, role = "secondary" }
            end
            if status == nil then
                return ui.row{}
            end

            local color = if status.paused then "secondaryForeground" else nil
            local props = {
                symbol = if status.paused then "pause.circle" else "timer",
                tint = color,
                onClick = function(_ctx: Context, _event: Event)
                    omniwm.provider.send("toggle-pause", {})
                end,
                look.text{
                    text = clock(status.remaining_secs),
                    color = color,
                    weight = "medium",
                    reserve = "00:00",
                },
            }
            if ctx.data and ctx.data.bar then
                return look.bar(ctx, props)
            end
            props.symbol, props.tint = nil, nil
            props.gap = 5
            return ui.row(props)
        end,
    },
}
