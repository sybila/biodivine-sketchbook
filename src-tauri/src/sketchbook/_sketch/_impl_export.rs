use biodivine_lib_param_bn::ModelAnnotation;

use crate::sketchbook::data_structs::{
    DatasetData, DynPropertyData, SketchData, StatPropertyData, UninterpretedFnData, VariableData,
};
use crate::sketchbook::{JsonSerde, Sketch};
use std::fs::File;
use std::io::Write;

impl Sketch {
    /// Convert the sketch instance into a custom (pretty) JSON string.
    ///
    /// See [SketchData::to_pretty_json_str] for details on the actual conversion to JSON.
    pub fn to_custom_json(&self) -> String {
        let sketch_data = SketchData::new_from_sketch(self);
        sketch_data.to_pretty_json_str()
    }

    /// Export the sketch instance into a custom JSON model format.
    ///
    /// See [SketchData::to_pretty_json_str] for details on the actual conversion to JSON.
    pub fn export_to_custom_json(&self, filepath: &str) -> Result<(), String> {
        let json_str = self.to_custom_json();
        let mut file = File::create(filepath).map_err(|e| e.to_string())?;
        // write sketch in JSON to the file
        file.write_all(json_str.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Sketch {
    /// Convert the sketch instance into a customized version of AEON model format.
    /// This format extends the standard AEON format for PSBN and layout, with additional
    /// information present in model annotations.
    ///
    /// This format is compatible with other biodivine tools, but the core does not
    /// cover all parts of the sketch. The remaining parts of the sketch are given
    /// via model annotations. Currently the annotations are given in json simply as
    ///   #!entity_type: ID: #`json_string`#
    /// These entities can be variables, functions, static/dynamic properties, and datasets.
    ///
    /// Note that Sketchbook supports more options for regulation essentiality than the standard
    /// AEON format allows (it distinguishes `False` from `Unknown`). Such specialized regulation
    /// types are made unspecified in the AEON core, but provided in full as part of the annotation.
    pub fn to_aeon(&self) -> String {
        // For standard part of aeon format, we use the transformation into aeon BN
        // This loses some info (specialized essentiality types), but that is preserved via annotations
        let bn = self.model.to_bn();
        let mut aeon_str = bn.to_string();

        // Set layout info
        let default_layout = self.model.get_default_layout();
        for (var_id, node) in default_layout.layout_nodes() {
            // write position in format #position:ID:X,Y
            let pos = node.get_position();
            let node_layout_str = format!("#position:{var_id}:{},{}\n", pos.0, pos.1);
            aeon_str.push_str(&node_layout_str);
        }

        // Set the rest using aeon model annotations
        let mut annotation = ModelAnnotation::new();

        // Annotations for static properties
        for (id, stat_prop) in self.properties.stat_props() {
            let prop_data_json = StatPropertyData::from_property(id, stat_prop).to_json_str();
            annotation.ensure_value(&["static_property", id.as_str()], &prop_data_json);
        }
        // Annotations for dynamic properties
        for (id, dyn_prop) in self.properties.dyn_props() {
            let prop_data_json = DynPropertyData::from_property(id, dyn_prop).to_json_str();
            annotation.ensure_value(&["dynamic_property", id.as_str()], &prop_data_json);
        }
        // Annotations for datasets
        for (id, dataset) in self.observations.datasets() {
            let dataset_data_json = DatasetData::from_dataset(id, dataset).to_json_str();
            annotation.ensure_value(&["dataset", id.as_str()], &dataset_data_json);
        }
        // Annotations for variable details
        for (var_id, variable) in self.model.variables() {
            let update_fn = self.model.get_update_fn(var_id).unwrap();
            let var_data_json = VariableData::from_var(var_id, variable, update_fn).to_json_str();
            annotation.ensure_value(&["variable", var_id.as_str()], &var_data_json);
        }
        // Annotations for function details
        for (fn_id, uninterpreted_fn) in self.model.uninterpreted_fns() {
            let fn_data_json = UninterpretedFnData::from_fn(fn_id, uninterpreted_fn).to_json_str();
            annotation.ensure_value(&["function", fn_id.as_str()], &fn_data_json);
        }

        // Push the annotations to the aeon string
        let annotation_str = annotation.to_string();
        aeon_str.push_str(&annotation_str);
        aeon_str
    }

    /// Export the sketch instance into a customized version of AEON model format.
    ///
    /// See [Sketch::to_aeon] for details on the actual conversion.
    pub fn export_to_aeon(&self, filepath: &str) -> Result<(), String> {
        let aeon_str = self.to_aeon();
        let mut file = File::create(filepath).map_err(|e| e.to_string())?;
        // write sketch in AEON to the file
        file.write_all(aeon_str.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::sketchbook::model::Monotonicity;
    use crate::sketchbook::Sketch;
    use std::fs::File;
    use std::io::Read;

    /// Load the test model containing regulations with all combinations of monotonicity
    /// and essentiality (including dual/non-monotonic regulations).
    fn load_various_regulations_sketch() -> Sketch {
        let mut json_sketch_file =
            File::open("../data/test_data/test_model_various_regulations.json").unwrap();
        let mut json_contents = String::new();
        json_sketch_file.read_to_string(&mut json_contents).unwrap();
        Sketch::from_custom_json(&json_contents).unwrap()
    }

    #[test]
    /// Test that dual (non-monotonic) regulations are part of the AEON core when exporting
    /// (using the standard `-*` syntax), and not just in the annotations.
    fn export_dual_regulations_natively() {
        let sketch = load_various_regulations_sketch();
        let aeon_str = sketch.to_aeon();

        let dual_regs: Vec<_> = aeon_str
            .lines()
            .filter(|line| line.contains("-*"))
            .collect();
        assert!(dual_regs.contains(&"B -* C"));
        assert!(dual_regs.contains(&"D -*? B"));
        assert!(dual_regs.contains(&"D -*? D"));
    }

    #[test]
    /// Test that a sketch with dual regulations can be exported to AEON and imported back
    /// without any loss of information (dual regulations are no longer lost or dependent on
    /// annotations during the round trip).
    fn export_and_import_round_trip() {
        let sketch = load_various_regulations_sketch();

        // Check the model itself (regulations) and not just the exported string.
        let reg_graph = sketch.model.to_reg_graph();
        let var_b = reg_graph.find_variable("B").unwrap();
        let var_c = reg_graph.find_variable("C").unwrap();
        let reg_bc = reg_graph.find_regulation(var_b, var_c).unwrap();
        assert_eq!(
            reg_bc.get_monotonicity(),
            Some(biodivine_lib_param_bn::Monotonicity::Dual)
        );
        assert_eq!(
            sketch
                .model
                .get_regulation_by_str("B", "C")
                .unwrap()
                .get_sign(),
            &Monotonicity::Dual
        );

        let aeon_str = sketch.to_aeon();
        let sketch_back = Sketch::from_aeon(&aeon_str).unwrap();
        assert_eq!(sketch, sketch_back);
    }
}
