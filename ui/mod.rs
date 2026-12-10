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
                    local maxStack
                    local _, link, _, _, _, _, stack = GetItemInfo(name)
                    maxStack = stack or count or 1
                    return name, texture, count, quality, canUse, price, maxStack, nil
                end
            end
        end
        "#,
    )
    .set_name("@octorealm\\api")
    .exec()
}
