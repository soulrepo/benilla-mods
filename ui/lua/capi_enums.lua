-- Generated from ClassicAPI's C++ (GPLv3, https://github.com/brues-code/ClassicAPI): every
-- RegisterIntegerEnum("Enum", name, entries) group. A group or value already set keeps it.
Enum = Enum or {}
local function group(name, t)
    local g = Enum[name] or {}
    for k, v in pairs(t) do if g[k] == nil then g[k] = v end end
    Enum[name] = g
end
group("PowerType", { HealthCost = -2, None = -1, Mana = 0, Rage = 1, Focus = 2, Energy = 3, ComboPoints = 4, Runes = 5, RunicPower = 6, SoulShards = 7, LunarPower = 8, HolyPower = 9, Alternate = 10, Maelstrom = 11, Chi = 12, Insanity = 13, BurningEmbers = 14, DemonicFury = 15, ArcaneCharges = 16, Fury = 17, Pain = 18, Essence = 19, RuneBlood = 20, RuneFrost = 21, RuneUnholy = 22, AlternateQuest = 23, AlternateEncounter = 24, AlternateMount = 25, Balance = 26, Happiness = 27, ShadowOrbs = 28, RuneChromatic = 29 })
group("SpellBookSpellBank", { Player = 0, Pet = 1 })
group("SpellBookItemType", { None = 0, Spell = 1, FutureSpell = 2, PetAction = 3, Flyout = 4 })
group("Vocalerrorsounds", { Inventoryfull = 0, Outofammo = 1, NoequipLevel = 2, NoequipEver = 3, BoundNodrop = 4, Itemcooling = 5, Cantdrinkmore = 6, Canteatmore = 7, Cantinvite = 8, Inviteebusy = 9, Targettoofar = 10, Invalidtarget = 11, Spellcooling = 12, CantlearnLevel = 13, Locked = 14, Nomana = 15, Notwhiledead = 16, Cantloot = 17, Cantcreate = 18, Declinegroup = 19, Alreadyingroup = 20, Alreadyinguild = 21, Cantaffordbankslot = 22, Toomanybankslots = 23, CanteatMoving = 24, Notabag = 25, Cantputbag = 26, Wrongslot = 27, Ammoonlyinbag = 28, Bagfull = 29, Itemmaxcount = 30, CantlootDidntkill = 31, CantlootWrongfacing = 32, CantlootLocked = 33, CantlootNotstandingObsolete = 34, CantlootToofar = 35, Cantattackrongdirection = 36, CantattackNotstandingObsolete = 37, CantattackNotarget = 38, Notenoughgold = 39, Notenoughmoney = 40, Cantequip2HSkill = 41, Cantequip2Hequipped = 42, Cantequip2HNoskill = 43, Notequippable = 44, Genericnotarget = 45, CantcastOutofrange = 46, Potioncooling = 47, Proficiencyneeded = 48, Mustequippitem = 49, Abilitycooling = 50, Cantuseitem = 51, Chestinuse = 52, FoodcoolingObsolete = 53, CanttaxiNomoney = 54, Cantuselocked = 55, Noequipslotavailable = 56, Cantusetoofar = 57, Cantswap = 58, CanttradeSoulbound = 59, Cantflyhere = 60, Itemlocked = 61, Guildpermissions = 62, Norage = 63, Noenergy = 64, Noessence = 65, Invaliditemtarget = 66, ExhaustedObsolete = 67 })
group("ItemSoundType", { Pickup = 0, Drop = 1, Use = 2, Close = 3 })
group("QuestFrequency", { Default = 0, Daily = 1, Weekly = 2, ResetByScheduler = 3 })
group("QuestClassification", { Important = 0, Legendary = 1, Campaign = 2, Calling = 3, Meta = 4, Recurring = 5, Questline = 6, Normal = 7, BonusObjective = 8, Threat = 9, WorldQuest = 10 })
group("ModelBlendOperation", { None = 0, Anim = 1 })
group("ModelSceneSetting", { AlignLightToOrbitDelta = 1 })
group("ModelSceneType", { MountJournal = 0, PetJournalCard = 1, ShopCard = 2, EncounterJournal = 3, PetJournalLoadout = 4, ArtifactTier2 = 5, ArtifactTier2ForgingScene = 6, ArtifactTier2SlamEffect = 7, CommentatorVictoryFanfare = 8, ArtifactRelicTalentEffect = 9, PvPWarModeOrb = 10, PvPWarModeFire = 11, PartyPose = 12, AzeriteItemLevelUpToast = 13, AzeritePowers = 14, AzeriteRewardGlow = 15 })
group("UIModelSceneActorFlag", { Deprecated1 = 1 })
group("UIModelSceneContext", { None = -1, PerksProgram = 0 })
group("UIModelSceneFlags", { SheatheWeapon = 1, HideWeapon = 2, Autodress = 4, NoCameraSpin = 8 })
group("InventoryType", { IndexNonEquipType = 0, IndexHeadType = 1, IndexNeckType = 2, IndexShoulderType = 3, IndexBodyType = 4, IndexChestType = 5, IndexWaistType = 6, IndexLegsType = 7, IndexFeetType = 8, IndexWristType = 9, IndexHandType = 10, IndexFingerType = 11, IndexTrinketType = 12, IndexWeaponType = 13, IndexShieldType = 14, IndexRangedType = 15, IndexCloakType = 16, Index2HweaponType = 17, IndexBagType = 18, IndexTabardType = 19, IndexRobeType = 20, IndexWeaponmainhandType = 21, IndexWeaponoffhandType = 22, IndexHoldableType = 23, IndexAmmoType = 24, IndexThrownType = 25, IndexRangedrightType = 26, IndexQuiverType = 27, IndexRelicType = 28, IndexProfessionToolType = 29, IndexProfessionGearType = 30, IndexEquipablespellOffensiveType = 31, IndexEquipablespellUtilityType = 32, IndexEquipablespellDefensiveType = 33, IndexEquipablespellWeaponType = 34 })
group("ItemClass", { Consumable = 0, Container = 1, Weapon = 2, Gem = 3, Armor = 4, Reagent = 5, Projectile = 6, Tradegoods = 7, ItemEnhancement = 8, Recipe = 9, CurrencyTokenObsolete = 10, Quiver = 11, Questitem = 12, Key = 13, PermanentObsolete = 14, Miscellaneous = 15, Glyph = 16, Battlepet = 17, WoWToken = 18, Profession = 19 })
group("ItemQuality", { Poor = 0, Common = 1, Uncommon = 2, Rare = 3, Epic = 4, Legendary = 5, Artifact = 6 })
group("GossipOptionStatus", { Unavailable = 1, Locked = 2, AlreadyComplete = 3 })
group("InputContext", { None = 0, Keyboard = 1, Mouse = 2, GamePad = 3 })
group("DamageMeterCombineSessionType", { None = 0, ChallengeMode = 1, Arena = 2, ArenaMultiRound = 3 })
group("DamageMeterOverrideType", { Ignore = 0, AllowFriendlyFire = 1, RedirectSourceToOwner = 2, RedirectSourceToAuraCaster = 3, IgnoreForAbsorbSpell = 4 })
group("DamageMeterStyle", { Default = 0, Thin = 1, Bordered = 2, FullBackground = 3 })
group("DamageMeterVisibility", { Always = 0, InCombat = 1, Hidden = 2, InGroup = 3 })
group("DamageMeterNumbers", { Minimal = 0, Compact = 1, Complete = 2 })
group("UICursorType", { Default = 0, Item = 1, Money = 2, Spell = 3, PetAction = 4, Merchant = 5, ActionBar = 6, Macro = 7, Ammo = 8, Pet = 9, GuildBank = 10, GuildBankMoney = 11, EquipmentSet = 12, Currency = 13, Flyout = 14, VoidItem = 15, BattlePet = 16, Mount = 17, Toy = 18, ConduitCollectionItem = 19, PerksProgramVendorItem = 20 })
group("BagSlotFlags", { DisableAutoSort = 1, ClassEquipment = 2, ClassConsumables = 4, ClassProfessionGoods = 8, ClassJunk = 16, ClassQuestItems = 32, ExcludeJunkSell = 64, ClassReagents = 128, ExpansionCurrent = 256, ExpansionLegacy = 512 })
group("ConsoleCommandType", { Macro = 2, Script = 3 })
group("ConsoleCategory", { Debug = 0, Graphics = 1, Console = 2, Combat = 3, Game = 4, Default = 5, Net = 6, Sound = 7, Gm = 8, Reveal = 9, None = 10 })
group("UnitAuraSortDirection", { Normal = 0, Reverse = 1 })
group("AddOnSecurityStatus", { Secure = 0, Insecure = 1, Banned = 2, NotAvailable = 3 })
group("AddOnEnableState", { None = 0, Some = 1, All = 2 })
group("ActionBarSet", { None = 0 })
