-- Ported from grom's benilla-octo (MIT OR Apache-2.0), classic_api/enums.rs: the modern
-- Enum groups ClassicAPI backports, with the modern numbers. A group or name already set
-- keeps its value.
Enum = Enum or {}
local function group(name, t)
    local g = Enum[name] or {}
    for k, v in pairs(t) do if g[k] == nil then g[k] = v end end
    Enum[name] = g
end
group("UIMapType", { Cosmic = 0, World = 1, Continent = 2, Zone = 3, Dungeon = 4, Micro = 5, Orphan = 6 })
group("PowerType", { HealthCost = -2, None = -1, Mana = 0, Rage = 1, Focus = 2, Energy = 3, ComboPoints = 4, Happiness = 4, Runes = 5, RunicPower = 6, SoulShards = 7, LunarPower = 8, HolyPower = 9, Alternate = 10, Maelstrom = 11, Chi = 12, Insanity = 13, Obsolete = 14, Obsolete2 = 15, ArcaneCharges = 16, Fury = 17, Pain = 18, NumPowerTypes = 19 })
group("ItemQuality", { Poor = 0, Standard = 1, Common = 1, Good = 2, Uncommon = 2, Rare = 3, Epic = 4, Legendary = 5, Artifact = 6, Heirloom = 7, WoWToken = 8 })
group("ItemClass", { Consumable = 0, Container = 1, Weapon = 2, Gem = 3, Armor = 4, Reagent = 5, Projectile = 6, Tradegoods = 7, ItemEnhancement = 8, Recipe = 9, CurrencyTokenObsolete = 10, Quiver = 11, Questitem = 12, Key = 13, PermanentObsolete = 14, Miscellaneous = 15, Glyph = 16, Battlepet = 17, WoWToken = 18, Profession = 19 })
group("SpellBookSpellBank", { Player = 0, Pet = 1 })
group("SpellBookItemType", { None = 0, Spell = 1, FutureSpell = 2, PetAction = 3, Flyout = 4 })
group("ScreenLocationType", { Center = 0, Left = 1, Right = 2, Top = 3, Bottom = 4, TopLeft = 5, TopRight = 6, LeftOutside = 7, RightOutside = 8, LeftRight = 9, TopBottom = 10, LeftRightOutside = 11 })
group("PartyCategory", { Home = 0, Instance = 1 })
group("PlayerSwingType", { MainHand = 0, OffHand = 1, Ranged = 2 })
group("SelfResurrectOptionType", { Spell = 0, Item = 1 })
group("AddOnSecurityStatus", { Secure = 0, Insecure = 1, Banned = 2, NotAvailable = 3 })
group("QuestFrequency", { Default = 0, Daily = 1, Weekly = 2, ResetByScheduler = 3 })
group("QuestClassification", { Important = 0, Legendary = 1, Campaign = 2, Calling = 3, Meta = 4, Recurring = 5, Questline = 6, Normal = 7, BonusObjective = 8, Threat = 9, WorldQuest = 10 })
group("ActionBarSet", { None = 0, Mkb = 1, Gamepad = 2, All = 3 })
group("AutoCompleteEntryFlag", { InGroup = 1, InGuild = 2, Friend = 4, Bnet = 8, InteractedWith = 16, Online = 32, InAOI = 64, AccountCharacter = 128, RecentPlayer = 256 })
group("AutoCompletePriority", { Other = 0, Interacted = 1, InGroup = 2, Guild = 3, Friend = 4, AccountCharacter = 5, AccountCharacterSameRealm = 6 })
group("InventoryType", { IndexNonEquipType = 0, IndexHeadType = 1, IndexNeckType = 2, IndexShoulderType = 3, IndexBodyType = 4, IndexChestType = 5, IndexWaistType = 6, IndexLegsType = 7, IndexFeetType = 8, IndexWristType = 9, IndexHandType = 10, IndexFingerType = 11, IndexTrinketType = 12, IndexWeaponType = 13, IndexShieldType = 14, IndexRangedType = 15, IndexCloakType = 16, Index2HweaponType = 17, IndexBagType = 18, IndexTabardType = 19, IndexRobeType = 20, IndexWeaponmainhandType = 21, IndexWeaponoffhandType = 22, IndexHoldableType = 23, IndexAmmoType = 24, IndexThrownType = 25, IndexRangedrightType = 26, IndexQuiverType = 27, IndexRelicType = 28, IndexProfessionToolType = 29, IndexProfessionGearType = 30, IndexEquipablespellOffensiveType = 31, IndexEquipablespellUtilityType = 32, IndexEquipablespellDefensiveType = 33, IndexEquipablespellWeaponType = 34 })
group("UICursorType", { Default = 0, Item = 1, Money = 2, Spell = 3, PetAction = 4, Merchant = 5, ActionBar = 6, Macro = 7, Ammo = 8, Pet = 9, GuildBank = 10, GuildBankMoney = 11, EquipmentSet = 12, Currency = 13, Flyout = 14, VoidItem = 15, BattlePet = 16, Mount = 17, Toy = 18, ConduitCollectionItem = 19, PerksProgramVendorItem = 20 })
group("ConsoleCategory", { Debug = 0, Graphics = 1, Console = 2, Combat = 3, Game = 4, Net = 6, Sound = 7, Gm = 8, Reveal = 9, None = 10 })
group("ConsoleCommandType", { Macro = 2, Script = 3 })
group("Base64Variant", { Standard = 0, UrlSafe = 1 })
group("CompressionMethod", { Deflate = 0, Zlib = 1, Gzip = 2 })
group("DurationTextBindingProperty", { RemainingDuration = 0, RemainingPercent = 1, ElapsedDuration = 2, ElapsedPercent = 3, TotalDuration = 4, StartTime = 5, EndTime = 6 })
group("DurationTimeModifier", { RealTime = 0, BaseTime = 1 })
group("FlightPathFaction", { Neutral = 0, Horde = 1, Alliance = 2 })
group("FlightPathState", { Current = 0, Reachable = 1, Unreachable = 2 })
group("InputContext", { None = 0, Keyboard = 1, Mouse = 2, GamePad = 3 })
group("ItemSoundType", { Pickup = 0, Drop = 1, Use = 2, Close = 3 })
group("ItemTryOnReason", { Success = 0, WrongRace = 1, NotEquippable = 2, DataPending = 3 })
group("StatusBarFillStyle", { Standard = 0, StandardNoRangeFill = 1, Center = 2, Reverse = 3 })
group("StatusBarInterpolation", { Immediate = 0, ExponentialEaseOut = 1 })
group("StatusBarTimerDirection", { ElapsedTime = 0, RemainingTime = 1 })
group("Vocalerrorsounds", { Inventoryfull = 0, Outofammo = 1, NoequipLevel = 2, NoequipEver = 3, BoundNodrop = 4, Itemcooling = 5, Cantdrinkmore = 6, Canteatmore = 7, Cantinvite = 8, Inviteebusy = 9, Targettoofar = 10, Invalidtarget = 11, Spellcooling = 12, CantlearnLevel = 13, Locked = 14, Nomana = 15, Notwhiledead = 16, Cantloot = 17, Cantcreate = 18, Declinegroup = 19, Alreadyingroup = 20, Alreadyinguild = 21, Cantaffordbankslot = 22, Toomanybankslots = 23, CanteatMoving = 24, Notabag = 25, Cantputbag = 26, Wrongslot = 27, Ammoonlyinbag = 28, Bagfull = 29, Itemmaxcount = 30, CantlootDidntkill = 31, CantlootWrongfacing = 32, CantlootLocked = 33, CantlootNotstandingObsolete = 34, CantlootToofar = 35, Cantattackrongdirection = 36, CantattackNotstandingObsolete = 37, CantattackNotarget = 38, Notenoughgold = 39, Notenoughmoney = 40, Cantequip2HSkill = 41, Cantequip2Hequipped = 42, Cantequip2HNoskill = 43, Notequippable = 44, Genericnotarget = 45, CantcastOutofrange = 46, Potioncooling = 47, Proficiencyneeded = 48, Mustequippitem = 49, Abilitycooling = 50, Cantuseitem = 51, Chestinuse = 52, FoodcoolingObsolete = 53, CanttaxiNomoney = 54, Cantuselocked = 55, Noequipslotavailable = 56, Cantusetoofar = 57, Cantswap = 58, CanttradeSoulbound = 59, Cantflyhere = 60, Itemlocked = 61, Guildpermissions = 62, Norage = 63, Noenergy = 64, Noessence = 65, Invaliditemtarget = 66, ExhaustedObsolete = 67 })
