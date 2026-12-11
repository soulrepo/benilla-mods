//! OctoWoW's own client API changes (see README.md), as Lua over the stock functions.

pub(crate) fn install(lua: &mlua::Lua) -> mlua::Result<()> {
    // The sell slot's item: its link as picked up, and its id (1.12's GetItemInfo takes no name).
    lua.globals().set(
        "__octorealm_sell_item",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(match &model.auction_sell_item {
                Some(item) => (item.link.clone(), Some(item.item_id)),
                None => (None, None),
            })
        })?,
    )?;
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
                    local link, id = __octorealm_sell_item()
                    local _, str, q, _, _, _, stack = GetItemInfo(id or 0)
                    local maxStack = stack or count or 1
                    -- No link kept from the pickup: one from the record's item string.
                    if not link and type(str) == "string" then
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

#[cfg(test)]
mod tests {
    use crate::script::cursor::CursorItem;
    use crate::script::*;

    /// Aegis_Exchange prices the sell slot's item by the id in GetAuctionSellItemInfo's link; a
    /// nil link left it never scanning.
    #[test]
    fn the_sell_slot_answers_its_link_and_max_stack() {
        let mut s = UiScript::new().expect("construct UiScript");
        s.set_item_template(
            2589,
            ItemTemplateView { name: "Linen Cloth".into(), stackable: 20, quality: 1, ..Default::default() },
        );
        s.set_auction(AuctionState::default());
        s.model_mut().auction_sell_item = Some(CursorItem {
            item_class: None,
            guid: 0x120,
            bag: 0,
            slot: 1,
            item_id: 2589,
            texture: None,
            link: Some("|cffffffff|Hitem:2589:0:0:0|h[Linen Cloth]|h|r".into()),
            count: None,
            quality: Some(1),
            equip_slots: Vec::new(),
            bar_placeable: false,
            consumable: false,
        });
        let (stack, link, _name): (Option<i64>, Option<String>, Option<String>) = s
            .eval("local v = { GetAuctionSellItemInfo() } return v[7], v[8], v[1]")
            .unwrap();
        let link = link.expect("a link");
        assert!(link.contains("|Hitem:2589:"), "{link}");
        assert_eq!(stack, Some(20));
    }
}
