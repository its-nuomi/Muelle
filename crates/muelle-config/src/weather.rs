//! Where the weather card looks: the location the user chose or Windows gave.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeatherLocationMode {
    #[default]
    Auto,
    City,
}

/// What the weather card is drawn on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeatherStyle {
    /// The Dock's own glass under a quiet tint, with its ink, as the clock.
    Glass,
    /// A blue sky, deeper at night.
    #[default]
    #[serde(other)]
    Sky,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeatherTemperatureUnit {
    Fahrenheit,
    #[default]
    #[serde(other)]
    Celsius,
}

impl WeatherTemperatureUnit {
    pub fn convert_celsius(self, value: f32) -> f32 {
        match self {
            Self::Celsius => value,
            Self::Fahrenheit => value * 1.8 + 32.0,
        }
    }
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherCity {
    pub label: String,
    pub latitude_e2: i32,
    pub longitude_e2: i32,
    /// IANA zone from the city lookup, when available. Older saved cities remain valid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

impl std::fmt::Debug for WeatherCity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WeatherCity(redacted)")
    }
}

impl WeatherCity {
    pub fn from_degrees(label: String, latitude: f64, longitude: f64) -> Option<Self> {
        let (latitude_e2, longitude_e2) = coarse_weather_coordinates(latitude, longitude)?;
        let city = Self {
            label,
            latitude_e2,
            longitude_e2,
            timezone: None,
        };
        city.valid().then_some(city)
    }

    pub fn valid(&self) -> bool {
        !self.label.trim().is_empty()
            && self.label.chars().count() <= 160
            && !self.label.chars().any(char::is_control)
            && (-9000..=9000).contains(&self.latitude_e2)
            && (-18000..=18000).contains(&self.longitude_e2)
    }
}

/// Approximate location only. No precise coordinate, location history or
/// device identifier is kept. The timestamp is the Windows fix's UTC time.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherLocation {
    pub latitude_e2: i32,
    pub longitude_e2: i32,
    pub updated_at: u64,
}

impl std::fmt::Debug for WeatherLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WeatherLocation(approximate, redacted)")
    }
}

impl WeatherLocation {
    pub fn from_degrees(latitude: f64, longitude: f64, updated_at: u64) -> Option<Self> {
        let (latitude_e2, longitude_e2) = coarse_weather_coordinates(latitude, longitude)?;
        let location = Self {
            latitude_e2,
            longitude_e2,
            updated_at,
        };
        location.valid().then_some(location)
    }

    pub fn valid(self) -> bool {
        (-9000..=9000).contains(&self.latitude_e2)
            && (-18000..=18000).contains(&self.longitude_e2)
            && self.updated_at > 0
            && self.updated_at < 253_402_300_800
    }
}

fn coarse_weather_coordinates(latitude: f64, longitude: f64) -> Option<(i32, i32)> {
    (latitude.is_finite()
        && longitude.is_finite()
        && (-90.0..=90.0).contains(&latitude)
        && (-180.0..=180.0).contains(&longitude))
    .then(|| {
        (
            (latitude * 100.0).round() as i32,
            (longitude * 100.0).round() as i32,
        )
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn automatic_city_tracks_its_fix_without_overriding_the_manual_city()
    -> Result<(), serde_json::Error> {
        let mut config: crate::Config = serde_json::from_str(
            r#"{
            "weatherLocation":{"latitudeE2":-1205,"longitudeE2":-7704,"updatedAt":1},
            "weatherAutoCity":{"label":"Lima","latitudeE2":-1205,"longitudeE2":-7704},
            "weatherCity":{"label":"Lisboa","latitudeE2":3872,"longitudeE2":-914}
        }"#,
        )?;
        assert_eq!(
            config
                .display_weather_city()
                .map(|city| city.label.as_str()),
            Some("Lima")
        );
        config.weather_location_mode = crate::WeatherLocationMode::City;
        assert_eq!(
            config
                .display_weather_city()
                .map(|city| city.label.as_str()),
            Some("Lisboa")
        );
        config.weather_location_mode = crate::WeatherLocationMode::Auto;
        config.weather_location = crate::WeatherLocation::from_degrees(1.0, 1.0, 2);
        assert!(
            config.display_weather_city().is_none(),
            "moving must never retain the wrong city name"
        );
        let config = config.sanitized();
        assert!(config.weather_auto_city.is_none());
        assert_eq!(
            config.weather_city.as_ref().map(|city| city.label.as_str()),
            Some("Lisboa")
        );
        assert!(!format!("{config:?}").contains("Lisboa"));
        Ok(())
    }

    #[test]
    fn temperature_units_preserve_old_defaults_and_round_trip() -> Result<(), serde_json::Error> {
        use crate::WeatherTemperatureUnit::{Celsius, Fahrenheit};
        let mut config: crate::Config =
            serde_json::from_str(r#"{"weather":false,"language":"es"}"#)?;
        assert_eq!(config.weather_temperature_unit, Celsius);
        assert!(!config.weather);
        config.weather_temperature_unit = Fahrenheit;
        let saved = serde_json::to_string(&config)?;
        assert!(saved.contains(r#""weatherTemperatureUnit":"fahrenheit""#));
        assert_eq!(serde_json::from_str::<crate::Config>(&saved)?, config);
        assert_eq!(
            serde_json::from_str::<crate::Config>(r#"{"weatherTemperatureUnit":"kelvin"}"#)?
                .weather_temperature_unit,
            Celsius
        );
        for (c, f) in [(0.0, 32.0), (100.0, 212.0), (-40.0, -40.0)] {
            assert!((Fahrenheit.convert_celsius(c) - f).abs() < 0.001);
            assert_eq!(Celsius.convert_celsius(c), c);
        }
        Ok(())
    }

    #[test]
    fn weather_city_is_explicit_preserves_auto_fix_and_validates_saved_data()
    -> Result<(), serde_json::Error> {
        let mut config: crate::Config = serde_json::from_str("{}")?;
        assert_eq!(
            config.weather_location_mode,
            crate::WeatherLocationMode::Auto
        );
        config.weather_location = crate::WeatherLocation::from_degrees(38.72, -9.14, 1);
        let automatic = config.weather_coordinates();
        config.weather_city = Some(crate::WeatherCity {
            label: "Lima, Perú".into(),
            latitude_e2: -1205,
            longitude_e2: -7704,
            timezone: None,
        });
        assert_eq!(config.weather_coordinates(), automatic);
        assert!(config.selected_weather_city().is_none());
        config.weather_location_mode = crate::WeatherLocationMode::City;
        assert_eq!(config.weather_coordinates(), Some((-1205, -7704)));
        let round_trip: crate::Config = serde_json::from_str(&serde_json::to_string(&config)?)?;
        assert_eq!(config, round_trip);
        config.weather_location_mode = crate::WeatherLocationMode::Auto;
        assert_eq!(config.weather_coordinates(), automatic);
        if let Some(city) = config.weather_city.as_mut() {
            city.label.push('\n');
        }
        config = config.sanitized();
        assert!(config.weather_city.is_none());
        config.weather_location_mode = crate::WeatherLocationMode::City;
        assert!(
            config.weather_coordinates().is_none(),
            "manual mode never falls back to Windows"
        );
        assert!(!format!("{config:?}").contains("1205"));
        Ok(())
    }

    #[test]
    fn weather_is_enabled_by_default_and_saves_only_a_valid_coarse_fix()
    -> Result<(), serde_json::Error> {
        let older: crate::Config = serde_json::from_str("{}")?;
        assert!(older.weather && older.weather_location.is_none());
        let disabled: crate::Config = serde_json::from_str(r#"{"weather":false}"#)?;
        assert!(!disabled.weather);
        let location = crate::WeatherLocation::from_degrees(38.72237, -9.13931, 1_795_680_000);
        let Some(location) = location else {
            panic!("valid weather coordinate");
        };
        assert_eq!(location.latitude_e2, 3872);
        assert_eq!(location.longitude_e2, -914);
        assert!(!format!("{location:?}").contains("3872"));
        assert!(crate::WeatherLocation::from_degrees(f64::NAN, 0.0, 1).is_none());
        let invalid: crate::Config = serde_json::from_str(
            r#"{"weather":true,"weatherLocation":{"latitudeE2":9001,"longitudeE2":0,"updatedAt":1}}"#,
        )?;
        assert!(invalid.sanitized().weather_location.is_none());
        Ok(())
    }
}
