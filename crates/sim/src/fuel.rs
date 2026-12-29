//! Litres and seconds throughout. The service owns the nozzle, the vehicle
//! owns the tank, and a delivery has its own cargo independent of engine fuel.
use crate::VehicleName;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Petrol,
    Diesel,
}
impl Grade {
    pub fn price(self) -> f64 {
        match self {
            Self::Petrol => 96.5,
            Self::Diesel => 89.4,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Petrol => "Petrol",
            Self::Diesel => "Diesel",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tank {
    pub grade: Grade,
    pub litres: f64,
    pub capacity: f64,
    consumption: f64,
}
impl Tank {
    pub fn new(name: VehicleName, share: f64) -> Self {
        use VehicleName::*;
        let (grade, capacity, consumption) = match name {
            Car => (Grade::Petrol, 37., 6.5),
            Bike => (Grade::Petrol, 12., 3.),
            Jeep => (Grade::Diesel, 57., 11.),
            Pickup => (Grade::Diesel, 75., 12.),
            Lorry => (Grade::Diesel, 350., 32.),
            Bus => (Grade::Diesel, 250., 26.),
        };
        Self { grade, capacity, litres: capacity * share.clamp(0., 1.), consumption }
    }
    pub fn share(&self) -> f64 {
        self.litres / self.capacity
    }
    pub fn space(&self) -> f64 {
        self.capacity - self.litres
    }
    /// Compress road distance for the shortened map. Idle consumption is time based.
    pub fn burn(&mut self, speed: f64, load: f64, dt: f64) {
        let road = speed.abs() * 9. * self.consumption / 100000. * (0.4 + load.clamp(0., 2.) * 1.6);
        self.litres = (self.litres - dt * (road + 0.07 * self.consumption / 3600.)).max(0.);
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Reserve {
    pub capacity: f64,
    pub litres: f64,
}
impl Reserve {
    fn new(capacity: f64, share: f64) -> Self {
        Self { capacity, litres: capacity * share }
    }
    pub fn accept(&mut self, cargo: &mut f64, dt: f64) {
        let sent = (*cargo).min(self.capacity - self.litres).min(45. * dt).max(0.);
        self.litres += sent;
        *cargo -= sent;
    }
}
#[derive(Clone, Debug)]
pub struct DepotStock {
    /// The outstanding freight survives local traffic being recycled. Only the
    /// assigned lorry advances it, and only while connected at the destination.
    pub outstanding: Option<Delivery>,
    pub bins: [Reserve; 2],
    pub delivered: f64,
    pub sold: f64,
}
impl DepotStock {
    pub fn new(id: usize, a: world::Station) -> Self {
        let volume = if a.lanes == 3 { 8000. } else { 4000. };
        let seed = world::hash2(id as i32, 22, 817);
        Self {
            outstanding: None,
            bins: [
                Reserve::new(volume, 0.21 + 0.6 * seed),
                Reserve::new(volume * 1.5, if id % 3 == 0 { 0.19 } else { 0.82 - seed * 0.56 }),
            ],
            delivered: 0.,
            sold: 0.,
        }
    }
    pub fn order(&self) -> Option<Grade> {
        if let Some(load) = self.outstanding {
            return Some(load.grade);
        }
        [Grade::Diesel, Grade::Petrol].into_iter().find(|&g| {
            let r = self.bins[g as usize];
            r.litres <= r.capacity * 0.25
        })
    }
    /// Create the manifest once. A future depot can reserve this quantity
    /// against its own inventory before assigning a truck to the trip.
    pub fn dispatch(&mut self, destination: usize) -> Option<Delivery> {
        if self.outstanding.is_none() {
            let grade = self.order()?;
            let r = self.bins[grade as usize];
            let cargo = (r.capacity * 0.8 - r.litres).min(3500.);
            self.outstanding = Some(Delivery { grade, destination, cargo });
        }
        self.outstanding
    }
    /// Returns true once the vehicle can disconnect.
    pub fn receive(&mut self, load: &mut Delivery, dt: f64) -> bool {
        if self.outstanding != Some(*load) {
            return true;
        }
        let r = &mut self.bins[load.grade as usize];
        let before = load.cargo;
        r.accept(&mut load.cargo, dt);
        self.delivered += before - load.cargo;
        let done = load.cargo <= 1e-6 || r.litres >= r.capacity;
        self.outstanding = (!done).then_some(*load);
        done
    }
    pub fn dispense(&mut self, tank: &mut Tank, want: f64, dt: f64, rate: f64) -> f64 {
        let r = &mut self.bins[tank.grade as usize];
        let sent = want.min(rate * dt).min(r.litres).min(tank.space()).max(0.);
        tank.litres += sent;
        r.litres -= sent;
        self.sold += sent;
        sent
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delivery {
    pub destination: usize,
    pub grade: Grade,
    pub cargo: f64,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Sale {
    pub station: usize,
    pub lane: usize,
    pub requested: f64,
    pub filled: f64,
    pub elapsed: f64,
    pub done: bool,
}
#[derive(Default)]
pub struct Network {
    pub stock: Vec<DepotStock>,
    pub sale: Option<Sale>,
    pub nearby: Option<(usize, usize)>,
    pub delivered: usize,
}
impl Network {
    pub fn new(land: &world::Land) -> Self {
        Self { stock: land.stations.iter().enumerate().map(|(i, &a)| DepotStock::new(i, a)).collect(), ..Default::default() }
    }
    pub fn request(&mut self, litres: f64) {
        if litres <= 0. {
            self.sale = None;
            return;
        }
        if let Some((station, lane)) = self.nearby.filter(|_| self.sale.is_none_or(|s| s.done)) {
            self.sale = Some(Sale { station, lane, requested: litres, ..Default::default() });
        }
    }
    pub fn attend(&mut self, nearby: Option<(usize, usize)>, off: bool, tank: &mut Tank, dt: f64) {
        self.nearby = nearby;
        let Some(s) = &mut self.sale else { return };
        if !off || nearby != Some((s.station, s.lane)) {
            self.sale = None;
            return;
        }
        if s.done {
            return;
        }
        s.elapsed += dt;
        if s.elapsed < 1.8 {
            return;
        }
        let stock = &mut self.stock[s.station];
        s.filled += stock.dispense(tank, s.requested - s.filled, dt, 1.2);
        s.done = s.filled + 1e-7 >= s.requested || tank.space() < 1e-7 || stock.bins[tank.grade as usize].litres < 1e-7;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_half_unloaded_tanker_can_be_replaced_without_duplicating_fuel() {
        let mut store =
            DepotStock { outstanding: None, bins: [Reserve::new(8000., 0.24), Reserve::new(12000., 0.72)], sold: 0., delivered: 0. };
        let mut load = store.dispatch(7).unwrap();
        assert_eq!(load.grade, Grade::Petrol);
        let original = load;
        assert!(!store.receive(&mut load, 30.));
        assert!(store.bins[0].litres > 0.25 * 8000.);
        assert_eq!(store.order(), Some(Grade::Petrol));
        let mut replacement = store.dispatch(7).unwrap();
        assert_eq!(replacement.cargo, original.cargo - 1350.);
        assert!(store.receive(&mut replacement, 90.));
        assert!(store.order().is_none());
        store.receive(&mut load, 10.);
        assert_eq!(store.delivered, original.cargo);
        assert_eq!(store.bins[0].litres, 0.24 * 8000. + original.cargo);
    }

    #[test]
    fn inventory_conserves_litres_on_cancellation_and_short_fill() {
        let bins = [Reserve::new(100., 1.), Reserve::new(100., 0.1)];
        let mut net = Network { stock: vec![DepotStock { outstanding: None, bins, delivered: 0., sold: 0. }], ..Default::default() };
        let mut t = Tank::new(VehicleName::Jeep, 0.);
        let pump = Some((0, 1));
        net.attend(pump, true, &mut t, 0.1);
        net.request(15.);
        for _ in 0..40 {
            net.attend(pump, true, &mut t, 0.1);
        }
        assert!((2.5..2.9).contains(&t.litres));
        net.attend(None, false, &mut t, 1.);
        assert!(net.sale.is_none());
        assert!((net.stock[0].bins[1].litres + t.litres - 10.).abs() < 1e-6);
        let left = net.stock[0].bins[1].litres;
        assert_eq!(net.stock[0].dispense(&mut t, 25., 25., 2.), left);
        assert_eq!(net.stock[0].bins[0].litres, 100.);
        let mut cargo = 130.;
        net.stock[0].bins[1].accept(&mut cargo, 20.);
        assert_eq!(cargo, 30.);
    }
}
