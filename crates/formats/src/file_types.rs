//! Which message each file type holds.
//!
//! The game knows this from the code that loads a file; the files themselves do not say.
//! `examples/file_types.rs` checks the table against an installed game.

/// Name of the message in files with this extension.
pub fn message_name(extension: &str) -> Option<&'static str> {
    TYPES.binary_search_by_key(&extension, |&(known, _)| known).ok().map(|at| TYPES[at].1)
}

/// Sorted by extension.
pub const TYPES: &[(&str, &str)] = &[
    ("actor", "ActorData"),
    ("aicardata", "AiCarData"),
    ("aisplinedata", "AISplineData"),
    ("aisplinegenomes", "AISplineGenomes"),
    ("animation", "AnimationData"),
    ("audioenginedata", "AudioEngineData"),
    ("audiosettings", "AudioSettingsData"),
    ("brakes", "BrakeDiscData"),
    ("brakesystem", "BrakesData"),
    ("camerasettings", "CameraSettings"),
    ("car", "CarData"),
    ("caranalogicsystem", "CarAnalogicSystemData"),
    ("cardesign", "CarDesignData"),
    ("cardisplaysystem", "CarDisplaySystemData"),
    ("carelectronics", "ElectronicsData"),
    ("carengine", "EngineData"),
    ("carexhaustbackfire", "CarExhaustBackFireData"),
    ("carfinalstate", "CarFinalStateData"),
    ("carkit", "CarKitData"),
    ("carledsystem", "CarLedSystemData"),
    ("carlightingsystem", "CarLightingSystemData"),
    ("carpart", "CarPartData"),
    ("carparticleemitterdata_emitterspack", "CarParticleEmitterData_EmittersPack"),
    ("carsetup", "CarSetupData"),
    ("carsetuplimits", "CarSetupDataLimits"),
    ("carsetupunits", "CarSetupDataUnits"),
    ("carshadingdynamicsetting", "CarShadingDynamicSetting"),
    ("carshadingglobalsetting", "CarShadingGlobalSetting"),
    ("carwipersystem", "CarWiperSystemData"),
    ("cloudsettings", "CloudSettings"),
    ("clutch", "ClutchData"),
    ("coilover", "CoiloverData"),
    ("compatiblepart", "CompatiblePartData"),
    ("compatiblerim", "CompatibleRimData"),
    ("compatibletyres", "CompatibleTyresData"),
    ("compoundgenerator", "TyreCompoundGeneratorData"),
    ("curve", "CurveDataEx"),
    ("curve4", "CurvesDataEx"),
    ("dampercurves", "DamperCurvesList"),
    ("design", "DesignData"),
    ("driverfinalstate", "DriverFinalStateData"),
    ("driverpart", "DriverPartData"),
    ("driverpreset", "DriverPresetData"),
    ("drivetrain", "DrivetrainData"),
    ("dynamictrackpreset", "DynamicTrackPresetData"),
    ("dynamictrackpresetcompressed", "DynamicTrackPresetCompressedData"),
    ("dynamictracksettings", "DynamicTrackSettingsData"),
    ("environmentshadingglobalsetting", "EnvironmentShadingGlobalSetting"),
    ("eventconfiguration", "SessionConfiguration"),
    ("fogsettings", "FogSettings"),
    ("gamemodesave", "GameModeSave"),
    ("gamemodeweather", "GameModeWeatherData"),
    ("gearbox", "GearBoxData"),
    ("graphicsoverride", "GraphicsSettingsOverride"),
    ("inputdeviceconfiguration", "InputDeviceConfiguration"),
    ("instancebrush", "InstanceBrushData"),
    ("keyboardinputconfiguration", "KeyboardInputConfiguration"),
    ("material", "MaterialData"),
    ("mechanicalcarpreset", "MechanicalCarPresetData"),
    ("mesh", "MeshData"),
    ("oemmultilayercolor", "OemMultilayerColorData"),
    ("oemsinglelayercolor", "OemSinglelayerColorData"),
    ("particleemitter", "ParticleEmitterData"),
    ("penaltyinvestigations", "PenaltyInvestigations"),
    ("penaltytransformations", "PenaltyTransformations"),
    ("postprocessing", "PostProcessingSettings"),
    ("racingsettingsassistpreset", "RacingSettingsAssistPreset"),
    ("reference", "AISplineReferenceData"),
    ("replaysettings", "ReplaySettings"),
    ("rimmesh", "RimMeshData"),
    ("scene", "SceneData"),
    ("seasondefinition", "SeasonDefinition"),
    ("sessionconfiguration", "SessionConfiguration"),
    ("settingspreset", "SettingsPreset"),
    ("showroom", "ShowroomData"),
    ("surface3d", "Surface3dData"),
    ("suspension", "SuspensionGeometryData"),
    ("table", "TableData"),
    ("terrainchart", "TerrainChartData"),
    ("terrainnew", "TerrainDataNew"),
    ("texture", "TextureMetadata"),
    ("thumbnailsettings", "ThumbnailSettings"),
    ("timezoneregioncollection", "TimezoneRegionCollection"),
    ("track", "TrackData"),
    ("trackcontrolpoints", "TrackControlPoints"),
    ("trafficsettings", "TrafficSettings"),
    ("tuningpart", "TuningPart"),
    ("turbo", "TurboData"),
    ("tvcamsettings", "TVCamSettings"),
    ("tyre", "TyresCompoundData"),
    ("tyremesh", "TyreMeshData"),
    ("tyretextures", "TyreTexturesData"),
    ("videosettings", "VideoSettings"),
    ("visualcarpreset", "VisualCarPresetData"),
    ("visualdriverpreset", "VisualDriverPresetData"),
    ("volumetricfogsettings", "VolumetricFogSettings"),
    ("weatherdata", "WeatherData"),
    ("weatherstationdata", "WeatherDayDataCollection"),
    ("wing", "WingData"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted() {
        assert!(TYPES.is_sorted());
        assert_eq!(message_name("wing"), Some("WingData"));
        assert_eq!(message_name("texturemips"), None);
    }
}
