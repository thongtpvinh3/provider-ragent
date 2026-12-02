use super::model::GuestOs;

pub const METRICS_PORT: u16 = 9100; // Port mặc định của Node Exporter

/* Xác định package cần cài đặt theo Guest OS */
pub(super) fn package(os: GuestOs) -> &'static str {
    match os {
        GuestOs::Ubuntu => "prometheus-node-exporter",
        GuestOs::Debian => "prometheus-node-exporter",
    }
}

/* Sinh danh sách lệnh khởi động và kiểm tra Node Exporter */
pub(super) fn commands(os: GuestOs) -> Vec<Vec<String>> {
    let service = match os {
        GuestOs::Ubuntu => "prometheus-node-exporter.service",
        GuestOs::Debian => "prometheus-node-exporter.service",
    };

    vec![
        vec!["systemctl".into(), "enable".into(), "--now".into(), service.into()],
        vec!["systemctl".into(), "is-active".into(), service.into()],
    ]
}