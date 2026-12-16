use crate::common::consts::TEMP_TYPE_MASK;

pub fn is_unclear(type_id: u32) -> bool {
    type_id == 0 || (type_id & TEMP_TYPE_MASK) != 0
}

pub fn should_be_replaced(curr_type_id: u32, new_type_id: u32) -> bool {
    if !is_unclear(curr_type_id) {
        return false;
    }
    !is_unclear(new_type_id)
}
