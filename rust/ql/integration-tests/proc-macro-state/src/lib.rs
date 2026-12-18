#[macros::register]
pub trait Get0 {
    fn get0(&self) -> u32;
}

pub struct A0;
impl Get0 for A0 {
    fn get0(&self) -> u32 {
        0
    }
}

#[macros::register]
pub trait Get1 {
    fn get1(&self) -> u32;
}

pub struct A1;
impl Get1 for A1 {
    fn get1(&self) -> u32 {
        1
    }
}

#[macros::register]
pub trait Get2 {
    fn get2(&self) -> u32;
}

pub struct A2;
impl Get2 for A2 {
    fn get2(&self) -> u32 {
        2
    }
}

#[macros::register]
pub trait Get3 {
    fn get3(&self) -> u32;
}

pub struct A3;
impl Get3 for A3 {
    fn get3(&self) -> u32 {
        3
    }
}

#[macros::register]
pub trait Get4 {
    fn get4(&self) -> u32;
}

pub struct A4;
impl Get4 for A4 {
    fn get4(&self) -> u32 {
        4
    }
}

#[macros::register]
pub trait Get5 {
    fn get5(&self) -> u32;
}

pub struct A5;
impl Get5 for A5 {
    fn get5(&self) -> u32 {
        5
    }
}

#[macros::register]
pub trait Get6 {
    fn get6(&self) -> u32;
}

pub struct A6;
impl Get6 for A6 {
    fn get6(&self) -> u32 {
        6
    }
}

#[macros::register]
pub trait Get7 {
    fn get7(&self) -> u32;
}

pub struct A7;
impl Get7 for A7 {
    fn get7(&self) -> u32 {
        7
    }
}

// gives other crates time to take over the proc-macro server used for the traits
#[macros::slow]
pub fn pause0() {}

#[macros::slow]
pub fn pause1() {}

#[macros::slow]
pub fn pause2() {}

#[macros::slow]
pub fn pause3() {}

#[macros::slow]
pub fn pause4() {}

#[macros::slow]
pub fn pause5() {}

#[macros::dispatch(Get0)]
pub enum E0 {
    A(A0),
}

pub fn call0(e: E0) -> u32 {
    e.get0()
}

#[macros::dispatch(Get1)]
pub enum E1 {
    A(A1),
}

pub fn call1(e: E1) -> u32 {
    e.get1()
}

#[macros::dispatch(Get2)]
pub enum E2 {
    A(A2),
}

pub fn call2(e: E2) -> u32 {
    e.get2()
}

#[macros::dispatch(Get3)]
pub enum E3 {
    A(A3),
}

pub fn call3(e: E3) -> u32 {
    e.get3()
}

#[macros::dispatch(Get4)]
pub enum E4 {
    A(A4),
}

pub fn call4(e: E4) -> u32 {
    e.get4()
}

#[macros::dispatch(Get5)]
pub enum E5 {
    A(A5),
}

pub fn call5(e: E5) -> u32 {
    e.get5()
}

#[macros::dispatch(Get6)]
pub enum E6 {
    A(A6),
}

pub fn call6(e: E6) -> u32 {
    e.get6()
}

#[macros::dispatch(Get7)]
pub enum E7 {
    A(A7),
}

pub fn call7(e: E7) -> u32 {
    e.get7()
}
