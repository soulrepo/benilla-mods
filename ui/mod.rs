//! OctoWoW's own client API changes (see README.md), as Lua over the stock functions.

pub(crate) fn install(lua: &mlua::Lua) -> mlua::Result<()> {
    lua.load(
        r#"
        -- GetAuctionSellItemInfo(): Octo's client adds maxStack and link (Blizzard_AuctionUI's
        -- CalculateAuctionDeposit reads maxStack).
        do
            local stock = GetAuctionSellItemInfo
            if stock then
                function GetAuctionSellItemInfo()
                    local name, texture, count, quality, canUse, price = stock()
                    -- An empty sell slot still answers a maxStack (the count, 1): the stock
                    -- AuctionFrameAuctions OnLoad works out a deposit before any item is placed.
                    if not name then return name, texture, count, quality, canUse, price, count or 1, nil end
                    local _, str, q, _, _, _, stack = GetItemInfo(name)
                    local maxStack = stack or count or 1
                    -- The slot item's hyperlink, built from 1.12's item string (no random suffix:
                    -- the sell slot does not say which one it holds).
                    local link
                    if type(str) == "string" then
                        local c = ITEM_QUALITY_COLORS and ITEM_QUALITY_COLORS[q or quality or 1]
                        local hex = (c and c.hex) or "|cffffffff"
                        link = hex .. "|H" .. str .. "|h[" .. name .. "]|h|r"
                    end
                    return name, texture, count, quality, canUse, price, maxStack, link
                end
            end
        end
        "#,
    )
    .set_name("@octorealm\\api")
    .exec()
}
