import java.lang.annotation.*;
import java.lang.reflect.AnnotatedElement;

class Test {
    @interface Hidden {}

    @Retention(RetentionPolicy.RUNTIME)
    @interface Visible {}

    @Repeatable(Container.class)
    @Retention(RetentionPolicy.SOURCE)
    @interface Repeated {}

    @Retention(RetentionPolicy.RUNTIME)
    @interface Container { Repeated[] value(); }

    void check(AnnotatedElement element) {
        element.isAnnotationPresent(Hidden.class); // $ Alert
        Test.class.getAnnotation(Hidden.class); // $ MISSING: Alert
        element.getDeclaredAnnotation(Hidden.class); // $ MISSING: Alert
        element.getAnnotationsByType(Hidden.class); // $ MISSING: Alert
        Test.class.getDeclaredAnnotationsByType(Hidden.class); // $ MISSING: Alert
        element.getAnnotation(Visible.class);
        element.getAnnotationsByType(Repeated.class);
        element.getDeclaredAnnotationsByType(Repeated.class);
        getAnnotation(Hidden.class);
    }

    void getAnnotation(Class<?> type) {}
}
