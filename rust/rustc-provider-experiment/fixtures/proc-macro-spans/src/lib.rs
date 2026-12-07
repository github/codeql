pub fn f(x: i32) -> bool { x > 0 }

pub mod m {
    use super::f;
    #[pm::probe]
    pub fn two() {
        let n = 3;
        for i in 0..n {
            assert!(f(i + 1));
        }
        assert!(!f(-n));
    }
}
