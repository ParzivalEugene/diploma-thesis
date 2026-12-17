use network_import::Bbox;
use road_graph::Coords;
use serde::{Deserialize, Serialize};

/// Предустановленный показательный маршрут для интерактивной демонстрации.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetRoute {
    pub id: String,
    pub title: String,
    pub description: String,
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub recommended_departure_min: u32,
    pub shift_night_min: u32,
    pub shift_peak_min: u32,
    pub shifts_route: bool,
}

/// Возвращает проверенный на `moscow.snapshot` набор маршрутов по Москве (WGS-84 `[lat, lon]`).
///
/// Все четыре пары меняют оптимальную траекторию между ночным срезом (`03:00`) и часом пик
/// (`08:30` или `18:30`).
pub fn default_moscow_presets() -> Vec<PresetRoute> {
    vec![
        PresetRoute {
            id: "strogino-vykhino".to_owned(),
            title: "Строгино — Выхино".to_owned(),
            description: "Ночью (03:00) маршрут идёт через центр (31,7 км), а в 08:30 и 18:30 перестраивается в объезд по кольцу (56,0 км, совпадение дуг 3,6%)".to_owned(),
            from: [55.8038, 37.4026],
            to: [55.7158, 37.8179],
            recommended_departure_min: 510,
            shift_night_min: 180,
            shift_peak_min: 510,
            shifts_route: true,
        },
        PresetRoute {
            id: "chertanovo-altufyevo".to_owned(),
            title: "Чертаново — Алтуфьево".to_owned(),
            description: "Юг — Север: ночью через город (34,5 км), в 08:30 и 18:30 перестраивается в объезд (58,6 км, совпадение дуг 1,5%)".to_owned(),
            from: [55.6225, 37.6048],
            to: [55.8989, 37.5872],
            recommended_departure_min: 510,
            shift_night_min: 180,
            shift_peak_min: 510,
            shifts_route: true,
        },
        PresetRoute {
            id: "tushino-marino".to_owned(),
            title: "Тушино — Марьино".to_owned(),
            description: "Северо-Запад — Юго-Восток: в 18:30 перестраивается с городского диаметра (31,6 км) на объезд (58,0 км, совпадение дуг 2,0%)".to_owned(),
            from: [55.8266, 37.4369],
            to: [55.6508, 37.7445],
            recommended_departure_min: 180,
            shift_night_min: 180,
            shift_peak_min: 1110,
            shifts_route: true,
        },
        PresetRoute {
            id: "misis-vdnh".to_owned(),
            title: "МИСИС — ВДНХ".to_owned(),
            description: "От кампуса НИТУ МИСИС на Октябрьской до ВДНХ: смена участка маршрута в вечерний пик 18:30 (совпадение дуг 76,8%)".to_owned(),
            from: [55.7273, 37.6075],
            to: [55.8298, 37.6331],
            recommended_departure_min: 510,
            shift_night_min: 180,
            shift_peak_min: 1110,
            shifts_route: true,
        },
    ]
}

pub(crate) fn filter_presets_for_bbox(presets: &[PresetRoute], bbox: Bbox) -> Vec<PresetRoute> {
    presets
        .iter()
        .filter(|preset| {
            let from_ok = Coords::new(preset.from[0], preset.from[1])
                .is_ok_and(|coords| bbox.contains(coords));
            let to_ok =
                Coords::new(preset.to[0], preset.to[1]).is_ok_and(|coords| bbox.contains(coords));
            from_ok && to_ok
        })
        .cloned()
        .collect()
}
