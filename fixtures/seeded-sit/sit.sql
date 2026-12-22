-- The seeded sit-target prim for the seeded-sit capture only. The harness
-- applies this to a disposable copy of fixtures/prim-updates/scene.db; the
-- committed prim-updates store stays at eight parts and the compressed
-- capture does not apply it.
--
-- 000d is its own root: SceneGroupID is this part, Position is zero and
-- LinkNumber is 1, as the box root is. Its prim row copies the extended-mesh
-- root (no hover text, no media, no looped sound, no particles and no
-- texture animation) and its shape row copies the looping-sound root, the
-- same plain PCode 9 box the probe capture uses.
--
-- The sit target is the state llSitTarget leaves (LSL_Api.cs 8539-8554
-- assigns SitTargetPosition and SitTargetOrientation only), so the offset and
-- rotation are set and SitTargetActive stays NULL: IsSitTargetSet derives
-- true from the non-zero offset (SceneObjectPart.cs 159-172). The offset is
-- per-axis distinct and exact in f32 (0.75, -1.5, 2.25); the rotation is the
-- unit quaternion (0.5, 0.5, 0.5, 0.5), whose wire packing round-trips
-- exactly. The camera offsets are exact, per-axis distinct and opposite
-- between eye and at, so an eye/at swap reddens the capture. ForceMouselook
-- is 1 so the response's flag is not the default false. sitactrange stays 0
-- (ScenePresence.cs 3489-3498 stays out), ObjectFlags stay 0
-- (no physics, no Scripted flag) and ScriptedSitOnly is not stored, so the
-- manual sit is not refused (ScenePresence.cs 3577-3582).

INSERT INTO prims
SELECT
  '65000000-0000-4000-8000-00000000000d' AS UUID,
  RegionUUID,
  CreationDate,
  'sit target' AS Name,
  '65000000-0000-4000-8000-00000000000d' AS SceneGroupID,
  Text,
  Description,
  SitName,
  TouchName,
  CreatorID,
  OwnerID,
  GroupID,
  LastOwnerID,
  OwnerMask,
  NextOwnerMask,
  GroupMask,
  EveryoneMask,
  BaseMask,
  PositionX,
  PositionY,
  PositionZ,
  142.0 AS GroupPositionX,
  128.0 AS GroupPositionY,
  40.0 AS GroupPositionZ,
  VelocityX,
  VelocityY,
  VelocityZ,
  AngularVelocityX,
  AngularVelocityY,
  AngularVelocityZ,
  AccelerationX,
  AccelerationY,
  AccelerationZ,
  RotationX,
  RotationY,
  RotationZ,
  RotationW,
  ObjectFlags,
  0.75 AS SitTargetOffsetX,
  -1.5 AS SitTargetOffsetY,
  2.25 AS SitTargetOffsetZ,
  0.5 AS SitTargetOrientW,
  0.5 AS SitTargetOrientX,
  0.5 AS SitTargetOrientY,
  0.5 AS SitTargetOrientZ,
  ColorR,
  ColorG,
  ColorB,
  ColorA,
  ClickAction,
  PayPrice,
  PayButton1,
  PayButton2,
  PayButton3,
  PayButton4,
  LoopedSound,
  LoopedSoundGain,
  TextureAnimation,
  ParticleSystem,
  OmegaX,
  OmegaY,
  OmegaZ,
  0.125 AS CameraEyeOffsetX,
  0.25 AS CameraEyeOffsetY,
  -0.5 AS CameraEyeOffsetZ,
  -0.125 AS CameraAtOffsetX,
  -0.25 AS CameraAtOffsetY,
  0.5 AS CameraAtOffsetZ,
  1 AS ForceMouselook,
  ScriptAccessPin,
  AllowedDrop,
  DieAtEdge,
  SalePrice,
  SaleType,
  Material,
  CollisionSound,
  CollisionSoundVolume,
  VolumeDetect,
  MediaURL,
  DynAttrs,
  PhysicsShapeType,
  Density,
  GravityModifier,
  Friction,
  Restitution,
  KeyframeMotion,
  AttachedPosX,
  AttachedPosY,
  AttachedPosZ,
  PassTouches,
  PassCollisions,
  Vehicle,
  RotationAxisLocks,
  RezzerID,
  PhysInertia,
  standtargetx,
  standtargety,
  standtargetz,
  sitactrange,
  6512 AS pseudocrc,
  sopanims,
  linksetdata,
  StartStr,
  SitTargetActive,
  1 AS LinkNumber
FROM prims WHERE UUID = '65000000-0000-4000-8000-000000000008';

INSERT INTO primshapes
SELECT
  '65000000-0000-4000-8000-00000000000d' AS UUID,
  Shape,
  ScaleX,
  ScaleY,
  ScaleZ,
  PCode,
  PathBegin,
  PathEnd,
  PathScaleX,
  PathScaleY,
  PathShearX,
  PathShearY,
  PathSkew,
  PathCurve,
  PathRadiusOffset,
  PathRevolutions,
  PathTaperX,
  PathTaperY,
  PathTwist,
  PathTwistBegin,
  ProfileBegin,
  ProfileEnd,
  ProfileCurve,
  ProfileHollow,
  Texture,
  ExtraParams,
  State,
  Media,
  LastAttachPoint,
  MatOvrd
FROM primshapes WHERE UUID = '65000000-0000-4000-8000-000000000007';