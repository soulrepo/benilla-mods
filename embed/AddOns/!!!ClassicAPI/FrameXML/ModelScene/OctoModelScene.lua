-- benilla-octo: this client has no ModelScene or Actor widgets. A <ModelScene> builds as a Frame
-- (OctoModelScene.xml's intrinsic) whose engine calls are no-ops, and an actor is a hidden Frame
-- with the actor calls as no-ops, so the dressing room's mount mode opens on an empty scene
-- instead of raising.

local function noop() end

local SCENE = {
	SetAllowOverlappedModels = noop, GetAllowOverlappedModels = function() return false end,
	SetCameraPosition = noop, GetCameraPosition = function() return 0, 0, 0 end,
	SetCameraOrientationByYawPitchRoll = noop, SetCameraOrientationByAxisVectors = noop,
	GetCameraForward = function() return 1, 0, 0 end, GetCameraRight = function() return 0, 1, 0 end,
	GetCameraUp = function() return 0, 0, 1 end,
	SetCameraFieldOfView = noop, GetCameraFieldOfView = function() return 0.9 end,
	SetCameraNearClip = noop, GetCameraNearClip = function() return 0.2 end,
	SetCameraFarClip = noop, GetCameraFarClip = function() return 100 end,
	SetLightVisible = noop, SetLightPosition = noop, SetLightDirection = noop,
	SetLightAmbientColor = noop, SetLightDiffuseColor = noop, SetLightType = noop,
	SetFogNear = noop, SetFogFar = noop, SetFogColor = noop, ClearFog = noop,
	SetViewInsets = noop, GetViewInsets = function() return 0, 0, 0, 0 end,
	SetDrawLayer = noop, SetPaused = noop,
	TakeActor = noop, GetNumActors = function() return 0 end,
	Project3DPointTo2D = function() return nil end,
	TraceSegment = function() return nil end,
}

function OctoModelScene_OnLoad(self)
	for k, f in pairs(SCENE) do
		if self[k] == nil then self[k] = f end
	end
end

local ACTOR = {
	SetModelByCreatureDisplayID = function(self) self.__loaded = false; return false end,
	SetModelByFileID = function(self) self.__loaded = false; return false end,
	SetModelByUnit = function(self) self.__loaded = false; return false end,
	ClearModel = noop, IsLoaded = function() return false end,
	SetPosition = noop, GetPosition = function() return 0, 0, 0 end,
	SetYaw = noop, GetYaw = function() return 0 end, SetPitch = noop, GetPitch = function() return 0 end,
	SetRoll = noop, GetRoll = function() return 0 end,
	SetAnimation = noop, SetAnimationBlendOperation = noop, PlayAnimationKit = noop,
	StopAnimationKit = noop, SetSpellVisualKit = noop, SetUseCenterForOrigin = noop,
	GetActiveBoundingBox = function() return nil end, GetMaxBoundingBox = function() return nil end,
	SetDesaturation = noop, SetParticleOverrideScale = noop, Dress = noop, Undress = noop,
	TryOn = noop, UndressSlot = noop, SetSheathed = noop, SetModelByHyperlink = function() return false end,
}

local function new_actor(parent)
	local actor = CreateFrame("Frame", nil, parent)
	actor:Hide()
	for k, f in pairs(ACTOR) do
		if actor[k] == nil then actor[k] = f end
	end
	if ModelSceneActorMixin then
		Mixin(actor, ModelSceneActorMixin)
		if actor.OnLoad then actor:OnLoad() end
	end
	return actor
end

function CreateActorPool(parent, template, resetFunc, capacity)
	local pool = CreateObjectPool(function() return new_actor(parent) end, resetFunc or function(_, actor)
		actor:Hide()
		if actor.ClearModel then actor:ClearModel() end
	end)
	return pool
end
CreateSecureActorPool = CreateActorPool
