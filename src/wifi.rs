use core::net::{Ipv4Addr, SocketAddrV4};

use defmt::{error, warn};
use embassy_executor::Spawner;
use embassy_net::{Ipv4Cidr, Runner, Stack, StackResources, StaticConfigV4};
use embassy_time::{Duration, Timer};
use esp_hal::{peripherals::WIFI, rng::Rng};
use esp_radio::{
    Controller, InitializationError,
    wifi::{
        AccessPointConfig, AuthMethod, ModeConfig, WifiApState, WifiController, WifiDevice,
        WifiError, WifiEvent,
    },
};
use static_cell::StaticCell;

const SSID: &str = "❤️";
const PASSWORD: &str = match option_env!("WIFI_PASSWORD") {
    Some(p) => p,
    None => "heart <3",
};
const AUTH_METHOD: AuthMethod = AuthMethod::Wpa2Personal;
const IP: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 1);

struct WiFi {
    runner: Runner<'static, WifiDevice<'static>>,
}

struct Dhcp {
    stack: Stack<'static>,
}

struct ApStart {
    controller: WifiController<'static>,
}

impl WiFi {
    async fn start(&mut self) {
        self.runner.run().await
    }
}

impl Dhcp {
    async fn start(&self) {
        use edge_dhcp::{
            io::{self, DEFAULT_SERVER_PORT},
            server::{Server, ServerOptions},
        };
        use edge_nal::UdpBind;
        use edge_nal_embassy::{Udp, UdpBuffers};

        let mut buf = [0u8; 1500];

        let mut gw_buf = [Ipv4Addr::UNSPECIFIED];

        let buffers = UdpBuffers::<3, 1024, 1024, 10>::new();
        let unbound_socket = Udp::new(self.stack, &buffers);
        let mut bound_socket = unbound_socket
            .bind(core::net::SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                DEFAULT_SERVER_PORT,
            )))
            .await
            .unwrap();

        loop {
            _ = io::server::run(
                &mut Server::<_, 64>::new_with_et(IP),
                &ServerOptions::new(IP, Some(&mut gw_buf)),
                &mut bound_socket,
                &mut buf,
            )
            .await
            .inspect_err(|e| warn!("DHCP server error: {:?}", e));
            Timer::after(Duration::from_millis(500)).await;
        }
    }
}

impl ApStart {
    async fn start(&mut self) {
        loop {
            if esp_radio::wifi::ap_state() == WifiApState::Started {
                // wait until we're no longer connected
                self.controller.wait_for_event(WifiEvent::ApStop).await;
                Timer::after(Duration::from_secs(5)).await
            }

            if !matches!(self.controller.is_started(), Ok(true)) {
                let client_config = ModeConfig::AccessPoint(
                    AccessPointConfig::default()
                        .with_ssid(SSID.into())
                        .with_auth_method(AUTH_METHOD)
                        .with_password(PASSWORD.into()),
                );
                self.controller.set_config(&client_config).unwrap();
                self.controller.start_async().await.unwrap();
            }
        }
    }
}

#[derive(defmt::Format)]
enum Error {
    InitializationError(InitializationError),
    WifiError(WifiError),
}

async fn new(wifi: WIFI<'static>) -> Result<(WiFi, Dhcp, ApStart), Error> {
    static ESP_RADIO_CTRL_CELL: StaticCell<Controller<'static>> = StaticCell::new();
    let esp_radio_ctrl = ESP_RADIO_CTRL_CELL
        .uninit()
        .write(esp_radio::init().map_err(Error::InitializationError)?);

    let (controller, interfaces) =
        esp_radio::wifi::new(esp_radio_ctrl, wifi, Default::default()).map_err(Error::WifiError)?;

    let device = interfaces.ap;

    let config = embassy_net::Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(IP, 24),
        gateway: None,
        dns_servers: Default::default(),
    });

    let rng = Rng::new();
    let seed = (rng.random() as u64) << 32 | rng.random() as u64;

    static RESOURCES_CELL: StaticCell<StackResources<3>> = StaticCell::new();
    let resources = RESOURCES_CELL.uninit().write(StackResources::<3>::new());

    // Init network stack
    let (stack, runner) = embassy_net::new(device, config, resources, seed);

    Ok((WiFi { runner }, Dhcp { stack }, ApStart { controller }))
}

pub async fn start_wifi(spawner: &Spawner, wifi: WIFI<'static>) {
    let Ok((wifi, dhcp, ap_start)) = new(wifi)
        .await
        .inspect_err(|e| error!("Failed to initialize WiFi: {:?}", e))
    else {
        return;
    };

    let web_stack = dhcp.stack;

    if let Err(e) = spawner.spawn(wifi_task(wifi)) {
        error!("Failed to start WiFi task: {:?}", e);
    }
    if let Err(e) = spawner.spawn(dhcp_task(dhcp)) {
        error!("Failed to start DHCP task: {:?}", e);
    }
    if let Err(e) = spawner.spawn(crate::web::server_task(web_stack)) {
        error!("Failed to start web server task: {:?}", e);
    }
    if let Err(e) = spawner.spawn(crate::web::telemetry_task()) {
        error!("Failed to start web telemetry task: {:?}", e);
    }
    if let Err(e) = spawner.spawn(ap_start_task(ap_start)) {
        error!("Failed to start AP-Start task: {:?}", e);
    }
}

#[embassy_executor::task]
async fn wifi_task(mut wifi: WiFi) {
    wifi.start().await;
}

#[embassy_executor::task]
async fn dhcp_task(dhcp: Dhcp) {
    dhcp.start().await;
}

#[embassy_executor::task]
async fn ap_start_task(mut ap_start: ApStart) {
    ap_start.start().await;
}
